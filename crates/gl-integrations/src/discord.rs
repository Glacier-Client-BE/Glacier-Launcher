//! Discord Rich Presence.
//!
//! The service keeps the wanted state (on or off, and which games run) and one
//! background thread makes Discord match it. Callers only report what happens;
//! they never wait for Discord, and it doesn't matter whether Discord is open
//! yet: the thread keeps trying quietly while presence is on.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use discord_rich_presence::activity::{Activity, Assets, Button, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use tracing::{debug, info};

const APPLICATION_ID: &str = "1482726422094024779";

/// How often to look for Discord while it is closed.
const RETRY: Duration = Duration::from_secs(15);
/// How often to send the same state again, which is how a restarted Discord is
/// noticed. Discord allows five updates per twenty seconds.
const REFRESH: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edition {
    Bedrock,
    Java,
    Horizon,
    /// One of our own games, by its name.
    Glacier(&'static str),
}

/// A running game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    pub edition: Edition,
    /// Version and client, for example "1.21.1 · Fabric".
    pub detail: String,
    /// The server or world it was started into, when known.
    pub place: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    /// Everything that is turned on in [`Config`].
    #[default]
    All,
    /// "Playing Minecraft" and nothing else.
    GameOnly,
    /// Like `All`, but nothing while only the launcher is open.
    WhilePlaying,
}

impl Mode {
    /// Unknown text shows the least: this is about privacy.
    pub fn from_setting(text: &str) -> Self {
        match text {
            "all" => Self::All,
            "playing" => Self::WhilePlaying,
            _ => Self::GameOnly,
        }
    }
}

/// What the user lets others see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
    pub mode: Mode,
    pub version: bool,
    pub server: bool,
    pub time: bool,
    pub button: bool,
    /// Shown while only the launcher is open.
    pub own_text: String,
}

const BUTTON_LABEL: &str = "Get Glacier";
const BUTTON_URL: &str = "https://glacierclient.xyz/downloads";

enum Event {
    Config(Config),
    Started { key: String, game: Game, at: i64 },
    Stopped { key: String },
}

/// Handle to the presence thread.
pub struct DiscordRpcService {
    events: Sender<Event>,
    connected: Arc<AtomicBool>,
}

impl Default for DiscordRpcService {
    fn default() -> Self {
        Self::new()
    }
}

impl DiscordRpcService {
    pub fn new() -> Self {
        let (events, inbox) = mpsc::channel();
        let connected = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&connected);
        let spawned = std::thread::Builder::new()
            .name("discord-presence".into())
            .spawn(move || run(&inbox, &flag));
        if let Err(err) = spawned {
            tracing::warn!("[Discord RPC] could not start: {err}");
        }
        Self { events, connected }
    }

    /// Follows the user's setting. Safe to call on every settings change.
    pub fn configure(&self, config: Config) {
        let _ = self.events.send(Event::Config(config));
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    /// `key` identifies the game until [`Self::game_stopped`].
    pub fn game_started(&self, key: impl Into<String>, game: Game) {
        let _ = self.events.send(Event::Started {
            key: key.into(),
            game,
            at: now_unix(),
        });
    }

    pub fn game_stopped(&self, key: impl Into<String>) {
        let _ = self.events.send(Event::Stopped { key: key.into() });
    }
}

/// What Discord should show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub details: String,
    pub state: String,
    pub image: &'static str,
    pub image_text: String,
    pub since: Option<i64>,
    pub button: bool,
}

impl Card {
    pub fn button_label(&self) -> Option<&'static str> {
        self.button.then_some(BUTTON_LABEL)
    }
}

/// The card for `game` (or for the launcher alone), with the time it started.
pub fn card(config: &Config, game: Option<(&Game, i64)>, launcher_since: i64) -> Option<Card> {
    if !config.enabled || (game.is_none() && config.mode == Mode::WhilePlaying) {
        return None;
    }
    let only_game = config.mode == Mode::GameOnly;
    let Some((game, since)) = game else {
        let own = config.own_text.trim();
        return Some(Card {
            details: "In the launcher".into(),
            state: match own {
                _ if only_game => String::new(),
                "" => "Choosing what to play".into(),
                own => own.chars().take(60).collect(),
            },
            image: "glacier_logo",
            image_text: "Glacier Launcher".into(),
            since: (config.time && !only_game).then_some(launcher_since),
            button: config.button && !only_game,
        });
    };
    if only_game {
        // Our own games are no Minecraft, so their card says which one it is.
        let (name, image) = match game.edition {
            Edition::Glacier(name) => (name, "glacier_logo"),
            _ => ("Minecraft", "minecraft_icon"),
        };
        return Some(Card {
            details: format!("Playing {name}"),
            state: String::new(),
            image,
            image_text: name.into(),
            since: None,
            button: false,
        });
    }
    let (name, image) = match game.edition {
        Edition::Bedrock => ("Minecraft Bedrock", "minecraft_icon"),
        Edition::Java => ("Minecraft Java", "minecraft_java"),
        Edition::Horizon => ("Minecraft on Horizon", "minecraft_java"),
        Edition::Glacier(name) => (name, "glacier_logo"),
    };
    let detail = config.version.then_some(game.detail.as_str());
    let place = game.place.as_deref().filter(|_| config.server);
    Some(Card {
        details: format!("Playing {name}"),
        state: detail
            .into_iter()
            .chain(place)
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
            .chars()
            .take(120)
            .collect(),
        image,
        image_text: name.into(),
        since: config.time.then_some(since),
        button: config.button,
    })
}

struct Wanted {
    config: Config,
    launcher_since: i64,
    /// In start order; the newest one is shown.
    games: Vec<(String, Game, i64)>,
}

impl Wanted {
    fn apply(&mut self, event: Event) {
        match event {
            Event::Config(config) => self.config = config,
            Event::Started { key, game, at } => {
                self.games.retain(|(k, _, _)| *k != key);
                self.games.push((key, game, at));
            }
            Event::Stopped { key } => self.games.retain(|(k, _, _)| *k != key),
        }
    }

    fn card(&self) -> Option<Card> {
        let newest = self.games.last().map(|(_, game, since)| (game, *since));
        card(&self.config, newest, self.launcher_since)
    }
}

fn run(inbox: &mpsc::Receiver<Event>, connected: &AtomicBool) {
    let mut wanted = Wanted {
        // Off until the settings are read.
        config: Config {
            enabled: false,
            mode: Mode::GameOnly,
            version: false,
            server: false,
            time: false,
            button: false,
            own_text: String::new(),
        },
        launcher_since: now_unix(),
        games: Vec::new(),
    };
    let mut client: Option<DiscordIpcClient> = None;
    let mut shown: Option<Card> = None;
    loop {
        connected.store(client.is_some(), Ordering::Relaxed);
        // No card, no connection: the wait ends with the next event.
        let wait = match (wanted.card().is_some(), client.is_some()) {
            (false, _) => Duration::MAX,
            (true, false) => RETRY,
            (true, true) => REFRESH,
        };
        let refresh = match inbox.recv_timeout(wait) {
            Ok(event) => {
                wanted.apply(event);
                // Several changes at once become one update.
                while let Ok(event) = inbox.try_recv() {
                    wanted.apply(event);
                }
                false
            }
            Err(RecvTimeoutError::Timeout) => true,
            // The launcher is closing. Discord clears the card by itself.
            Err(RecvTimeoutError::Disconnected) => return,
        };

        let card = wanted.card();
        if !refresh && client.is_some() && card == shown {
            continue;
        }
        let Some(card) = card else {
            if let Some(mut open) = client.take() {
                let _ = open.clear_activity();
                let _ = open.close();
            }
            shown = None;
            continue;
        };
        if client.is_none() {
            client = connect();
        }
        if let Some(open) = client.as_mut() {
            match send(open, &card) {
                Ok(()) => shown = Some(card),
                Err(err) => {
                    debug!("[Discord RPC] lost the connection: {err}");
                    client = None;
                    shown = None;
                }
            }
        }
    }
}

fn connect() -> Option<DiscordIpcClient> {
    let mut client = DiscordIpcClient::new(APPLICATION_ID).ok()?;
    match client.connect() {
        Ok(()) => {
            info!("[Discord RPC] connected");
            Some(client)
        }
        // Normal while Discord is closed.
        Err(_) => None,
    }
}

fn send(client: &mut DiscordIpcClient, card: &Card) -> Result<(), String> {
    let mut activity = Activity::new().details(&card.details);
    if let Some(since) = card.since {
        activity = activity.timestamps(Timestamps::new().start(since));
    }
    if let Some(label) = card.button_label() {
        activity = activity.buttons(vec![Button::new(label, BUTTON_URL)]);
    }
    let mut assets = Assets::new()
        .large_image(card.image)
        .large_text(&card.image_text);
    if card.image != "glacier_logo" {
        assets = assets
            .small_image("glacier_logo")
            .small_text("Glacier Launcher");
    }
    activity = activity.assets(assets);
    // Discord refuses a state shorter than two characters.
    if card.state.chars().count() >= 2 {
        activity = activity.state(&card.state);
    }
    client.set_activity(activity).map_err(|e| e.to_string())?;
    // Every update is answered. Unread answers would fill the pipe.
    let (opcode, answer) = client.recv().map_err(|e| e.to_string())?;
    if opcode == 2 {
        return Err(format!("closed by Discord: {answer}"));
    }
    if answer["evt"] == "ERROR" {
        debug!("[Discord RPC] update refused: {}", answer["data"]);
    }
    Ok(())
}

/// The client a Bedrock DLL belongs to. Never guesses: an unknown file is a
/// "custom client".
pub fn bedrock_client_name(dll_path: Option<&str>) -> &'static str {
    let Some(path) = dll_path.filter(|p| !p.trim().is_empty()) else {
        return "Vanilla";
    };
    // The file and its folder only, so a Windows user name can't match.
    let tail = path
        .rsplit(['/', '\\'])
        .take(2)
        .collect::<Vec<_>>()
        .join("/")
        .to_lowercase();
    [
        ("flarial", "Flarial"),
        ("latite", "Latite"),
        ("oderso", "OderSo"),
        ("levi", "LeviLamina"),
        ("glacier", "Glacier Client"),
    ]
    .into_iter()
    .find(|(needle, _)| tail.contains(needle))
    .map_or("Custom client", |(_, name)| name)
}

/// "fabric-loader-0.16.5-1.21.1" becomes "1.21.1 · Fabric".
pub fn java_version_label(version_id: &str) -> String {
    let id = version_id.trim();
    for (prefix, name) in [("fabric-loader-", "Fabric"), ("quilt-loader-", "Quilt")] {
        if let Some((_, game)) = id.strip_prefix(prefix).and_then(|r| r.split_once('-')) {
            return format!("{game} · {name}");
        }
    }
    if let Some(version) = id.strip_prefix("neoforge-") {
        return format!("NeoForge {version}");
    }
    if let Some((game, _)) = id.split_once("-forge") {
        return format!("{game} · Forge");
    }
    id.to_string()
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started(key: &str, edition: Edition, at: i64) -> Event {
        Event::Started {
            key: key.into(),
            game: Game {
                edition,
                detail: "1.21.1 · Fabric".into(),
                place: Some("play.example.net".into()),
            },
            at,
        }
    }

    fn everything() -> Config {
        Config {
            enabled: true,
            mode: Mode::All,
            version: true,
            server: true,
            time: true,
            button: true,
            own_text: String::new(),
        }
    }

    #[test]
    fn only_what_is_allowed_is_shown() {
        let game = Game {
            edition: Edition::Java,
            detail: "1.21.1 · Fabric".into(),
            place: Some("play.example.net".into()),
        };
        let show = |c: &Config| card(c, Some((&game, 10)), 1).unwrap();
        let all = everything();
        assert_eq!(show(&all).state, "1.21.1 · Fabric · play.example.net");
        assert_eq!(show(&all).since, Some(10));

        let private = Config {
            server: false,
            time: false,
            button: false,
            ..everything()
        };
        let c = show(&private);
        assert_eq!(
            (c.state.as_str(), c.since, c.button),
            ("1.21.1 · Fabric", None, false)
        );

        // "Only the game" wins over every switch.
        let c = show(&Config {
            mode: Mode::GameOnly,
            own_text: "secret".into(),
            ..everything()
        });
        assert_eq!(
            (c.details.as_str(), c.state.as_str(), c.since, c.button),
            ("Playing Minecraft", "", None, false)
        );
        assert!(!format!("{c:?}").contains("Java"));

        let playing = Config {
            mode: Mode::WhilePlaying,
            ..everything()
        };
        assert_eq!(card(&playing, None, 1), None);
        assert_eq!(show(&playing), show(&all));
        assert_eq!(Mode::from_setting("something new"), Mode::GameOnly);
    }

    #[test]
    fn our_own_games_are_named_even_when_only_the_game_is_shown() {
        let game = Game {
            edition: Edition::Glacier("Lost in the Forest"),
            detail: "0.6.0".into(),
            place: None,
        };
        for mode in [Mode::All, Mode::GameOnly, Mode::WhilePlaying] {
            let c = card(
                &Config {
                    mode,
                    ..everything()
                },
                Some((&game, 10)),
                1,
            )
            .unwrap();
            assert_eq!(
                (c.details.as_str(), c.image),
                ("Playing Lost in the Forest", "glacier_logo")
            );
            assert_eq!(c.state.is_empty(), mode == Mode::GameOnly);
        }
    }

    #[test]
    fn closing_one_game_goes_back_to_the_other_with_its_own_time() {
        let mut w = Wanted {
            config: everything(),
            launcher_since: 1,
            games: Vec::new(),
        };
        assert_eq!(w.card().unwrap().since, Some(1));
        w.apply(started("java", Edition::Java, 10));
        w.apply(started("bedrock", Edition::Bedrock, 20));
        assert_eq!(w.card().unwrap().details, "Playing Minecraft Bedrock");
        w.apply(Event::Stopped {
            key: "bedrock".into(),
        });
        let card = w.card().unwrap();
        assert_eq!(
            (card.details.as_str(), card.since),
            ("Playing Minecraft Java", Some(10))
        );
        w.apply(Event::Stopped { key: "java".into() });
        assert_eq!(w.card().unwrap().details, "In the launcher");
    }

    #[test]
    fn a_game_started_while_presence_is_off_shows_once_it_is_turned_on() {
        let mut w = Wanted {
            config: Config {
                enabled: false,
                ..everything()
            },
            launcher_since: 1,
            games: Vec::new(),
        };
        w.apply(started("h", Edition::Horizon, 10));
        assert_eq!(w.card(), None);
        w.apply(Event::Config(everything()));
        assert_eq!(w.card().unwrap().details, "Playing Minecraft on Horizon");
    }

    #[test]
    fn clients_are_named_by_their_file_and_never_guessed() {
        assert_eq!(bedrock_client_name(None), "Vanilla");
        assert_eq!(
            bedrock_client_name(Some(r"C:\Users\latite\clients\flarial\Flarial.dll")),
            "Flarial"
        );
        assert_eq!(
            bedrock_client_name(Some(r"C:\g\clients\oderso\v3.dll")),
            "OderSo"
        );
        assert_eq!(
            bedrock_client_name(Some(r"C:\Users\latite\Desktop\my.dll")),
            "Custom client"
        );
    }

    #[test]
    fn loader_versions_read_like_a_person_would_say_them() {
        for (id, label) in [
            ("1.21.1", "1.21.1"),
            ("fabric-loader-0.16.5-1.21.1", "1.21.1 · Fabric"),
            ("1.20.1-forge-47.2.0", "1.20.1 · Forge"),
            ("neoforge-21.1.77", "NeoForge 21.1.77"),
        ] {
            assert_eq!(java_version_label(id), label);
        }
    }
}
