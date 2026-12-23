//! Servers hosted from Glacier. Each server is a `horizon-server` folder at
//! `<clients>/horizon/servers/<id>/` with its own `server.toml`. Every operation runs the
//! `horizon-server` program that ships in the installed Horizon build, with `--dir <folder>`:
//! `init` and `config set` (create), `start` / `stop` / `restart`, `status --json`, `cmd`, `logs`,
//! `panel`, `backup`, `backups --json` and `config --json`. Tailscale is read with
//! `tailscale status --json`. The EULA answer is only passed on as `--eula` for an explicit yes
//! from the UI; nothing here stores it.
//!
//! The pure parts (argument lists, JSON reading, folder and port picks) are unit tested at the bottom.

use std::net::{TcpListener, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use gl_clients::horizon::{self as hz, InstallState};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::State;

use crate::state::AppState;

#[cfg(windows)]
const PROGRAM: &str = "horizon-server.exe";
#[cfg(not(windows))]
const PROGRAM: &str = "horizon-server";

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const DEFAULT_GAME_PORT: u16 = 25565;
const DEFAULT_PANEL_PORT: u16 = 8130;
const GAME_MODES: [&str; 4] = ["survival", "creative", "adventure", "spectator"];
const DIFFICULTIES: [&str; 4] = ["peaceful", "easy", "normal", "hard"];
const NOT_INSTALLED: &str = "The Horizon build you have has no horizon-server program, so servers can't run. Install a build that includes it from Versions.";

// ----- Shapes ------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlayerInfo {
    pub name: String,
    pub uuid: String,
    pub ping: Option<u64>,
}

/// What `horizon-server status --json` says (its control API's status).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    pub phase: String,
    pub uptime: Option<u64>,
    pub crashes: u64,
    pub last_crash: Option<String>,
    pub tps: Option<f64>,
    pub mspt: Option<f64>,
    pub players: Vec<PlayerInfo>,
    pub max_players: Option<u64>,
    pub ram_bytes: Option<u64>,
    pub cpu_percent: Option<f64>,
    pub paused: bool,
    pub update_available: Option<String>,
}

impl Status {
    pub fn stopped() -> Self {
        Self {
            phase: "stopped".into(),
            ..Self::default()
        }
    }

    pub fn parse(v: &Value) -> Self {
        let game = &v["sample"]["game"];
        Self {
            phase: v["phase"].as_str().unwrap_or("stopped").to_string(),
            uptime: v["engine_uptime_seconds"].as_u64(),
            crashes: v["crashes"].as_u64().unwrap_or(0),
            last_crash: v["last_crash"].as_str().map(str::to_string),
            tps: game["tps"].as_f64(),
            mspt: game["mspt"]["average"].as_f64(),
            players: game["players"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| PlayerInfo {
                    name: p["name"].as_str().unwrap_or_default().to_string(),
                    uuid: p["uuid"].as_str().unwrap_or_default().to_string(),
                    ping: p["ping"].as_u64(),
                })
                .collect(),
            max_players: game["max_players"].as_u64(),
            ram_bytes: v["sample"]["rss_bytes"].as_u64(),
            cpu_percent: v["sample"]["cpu_percent"].as_f64(),
            paused: game["paused"] == true,
            update_available: v["update"]["available"].as_str().map(str::to_string),
        }
    }

    pub fn running(&self) -> bool {
        self.phase != "stopped"
    }
}

/// The settings Glacier shows, read from `horizon-server config --json`. Only these keys leave
/// this module: the rest of the config (including the control API's token) is never returned.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub motd: Option<String>,
    pub port: Option<u16>,
    pub max_players: Option<u64>,
    pub game_mode: Option<String>,
    pub difficulty: Option<String>,
    /// Friends only: the whitelist is on.
    pub whitelist: Option<bool>,
    pub online_mode: Option<bool>,
    pub panel_bind: Option<String>,
}

pub fn settings_of(config: &Value) -> Settings {
    Settings {
        motd: config["server"]["motd"].as_str().map(str::to_string),
        port: config["server"]["port"]
            .as_u64()
            .and_then(|p| u16::try_from(p).ok()),
        max_players: config["server"]["max_players"].as_u64(),
        game_mode: config["world"]["game_mode"].as_str().map(str::to_string),
        difficulty: config["world"]["difficulty"].as_str().map(str::to_string),
        whitelist: config["server"]["whitelist"].as_bool(),
        online_mode: config["server"]["online_mode"].as_bool(),
        panel_bind: config["panel"]["bind"].as_str().map(str::to_string),
    }
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ServerSummary {
    pub id: String,
    pub name: String,
    pub dir: String,
    pub running: bool,
    pub phase: String,
    pub uptime_seconds: Option<u64>,
    pub crashes: u64,
    pub last_crash: Option<String>,
    pub tps: Option<f64>,
    pub mspt: Option<f64>,
    pub players: Vec<PlayerInfo>,
    pub max_players: Option<u64>,
    pub ram_bytes: Option<u64>,
    pub cpu_percent: Option<f64>,
    pub paused: bool,
    pub update_available: Option<String>,
    pub port: Option<u16>,
    pub game_mode: Option<String>,
    pub difficulty: Option<String>,
    pub online_mode: Option<bool>,
    pub friends_only: Option<bool>,
    /// What friends on this network type in: this computer's LAN address and the game port.
    pub address: Option<String>,
}

fn summary(id: &str, dir: &Path, status: &Status, settings: &Settings) -> ServerSummary {
    ServerSummary {
        id: id.to_string(),
        name: settings
            .motd
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .unwrap_or(id)
            .to_string(),
        dir: dir.to_string_lossy().into_owned(),
        running: status.running(),
        phase: status.phase.clone(),
        uptime_seconds: status.uptime,
        crashes: status.crashes,
        last_crash: status.last_crash.clone(),
        tps: status.tps,
        mspt: status.mspt,
        players: status.players.clone(),
        max_players: status.max_players.or(settings.max_players),
        ram_bytes: status.ram_bytes,
        cpu_percent: status.cpu_percent,
        paused: status.paused,
        update_available: status.update_available.clone(),
        port: settings.port,
        game_mode: settings.game_mode.clone(),
        difficulty: settings.difficulty.clone(),
        online_mode: settings.online_mode,
        friends_only: settings.whitelist,
        address: None,
    }
}

/// A new server, as the Create form asks for it.
#[derive(Debug, Clone, PartialEq)]
pub struct NewServer {
    pub name: String,
    pub world: WorldSource,
    pub game_mode: String,
    pub difficulty: String,
    pub max_players: u32,
    /// Only listed players (and operators) may join. Off: anyone with the address may.
    pub friends_only: bool,
    /// Check players' Minecraft accounts (online mode). Turned off only when asked.
    pub check_accounts: bool,
    pub players: Vec<String>,
    pub eula: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum WorldSource {
    /// A new world; an empty seed is a random one.
    New { seed: String },
    /// A copy of one of the player's worlds (its folder, with a level.dat).
    Copy(PathBuf),
}

// ----- Pure helpers (unit tested) ----------------------------------------------------------------

/// A folder name for a server name: lower case letters, digits and dashes.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "server".into()
    } else {
        out
    }
}

/// A Minecraft user name: 1 to 16 letters, digits or underscores.
pub fn valid_player_name(name: &str) -> bool {
    (1..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// The `horizon-server` arguments that come before the subcommand: `--dir <folder> <args>`.
pub fn server_args<S: AsRef<str>>(dir: &Path, args: &[S]) -> Vec<String> {
    let mut out = vec!["--dir".to_string(), dir.to_string_lossy().into_owned()];
    out.extend(args.iter().map(|a| a.as_ref().to_string()));
    out
}

/// Checks a new server before anything is written. The EULA must be agreed to explicitly.
pub fn validate_new(spec: &NewServer) -> Result<(), String> {
    if !spec.eula {
        return Err("Agree to the Minecraft EULA to create a server.".into());
    }
    let name = spec.name.trim();
    if name.is_empty() {
        return Err("Give the server a name.".into());
    }
    if name.chars().count() > 48 || name.chars().any(char::is_control) {
        return Err("The name can be at most 48 characters, on one line.".into());
    }
    if !GAME_MODES.contains(&spec.game_mode.as_str()) {
        return Err(format!("Unknown game mode: {}", spec.game_mode));
    }
    if !DIFFICULTIES.contains(&spec.difficulty.as_str()) {
        return Err(format!("Unknown difficulty: {}", spec.difficulty));
    }
    if !(1..=1000).contains(&spec.max_players) {
        return Err("Max players must be from 1 to 1000.".into());
    }
    if let Some(bad) = spec.players.iter().find(|p| !valid_player_name(p)) {
        return Err(format!(
            "{bad:?} is not a Minecraft name (1 to 16 letters, digits or underscores)."
        ));
    }
    match &spec.world {
        WorldSource::New { seed } => {
            if seed.len() > 128 || seed.chars().any(char::is_control) {
                return Err("The seed is too long or has line breaks.".into());
            }
        }
        WorldSource::Copy(from) => {
            if !from.join("level.dat").is_file() {
                return Err(format!(
                    "{} is not a world (it has no level.dat).",
                    from.display()
                ));
            }
        }
    }
    Ok(())
}

/// Reads the Create form's JSON. Missing optional fields take the defaults of the Create form.
pub fn parse_new_server(args: &Value) -> Result<NewServer, String> {
    let text = |key: &str, default: &str| -> String {
        let t = args[key].as_str().unwrap_or_default().trim();
        if t.is_empty() {
            default.to_string()
        } else {
            t.to_string()
        }
    };
    let world = match args["world"].as_str().unwrap_or("new") {
        "copy" => {
            let from = args["copyFrom"].as_str().unwrap_or_default().trim();
            if from.is_empty() {
                return Err("Pick the world to copy.".into());
            }
            WorldSource::Copy(PathBuf::from(from))
        }
        _ => WorldSource::New {
            seed: args["seed"].as_str().unwrap_or_default().trim().to_string(),
        },
    };
    let players = args["players"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect();
    Ok(NewServer {
        name: text("name", ""),
        world,
        game_mode: text("gameMode", "survival"),
        difficulty: text("difficulty", "normal"),
        max_players: args["maxPlayers"]
            .as_u64()
            .unwrap_or(10)
            .min(u64::from(u32::MAX)) as u32,
        friends_only: args["friendsOnly"].as_bool().unwrap_or(true),
        check_accounts: args["checkAccounts"].as_bool().unwrap_or(true),
        players,
        eula: args["eula"].as_bool() == Some(true),
    })
}

/// The `horizon-server init` arguments for a new server (`--dir` is added by [`server_args`]).
pub fn init_args(spec: &NewServer, world: &str, port: u16) -> Vec<String> {
    let mut args: Vec<String> = vec!["init".into(), "--yes".into()];
    if spec.eula {
        args.push("--eula".into());
    }
    args.extend(["--world".into(), world.to_string()]);
    if let WorldSource::New { seed } = &spec.world {
        let seed = seed.trim();
        if !seed.is_empty() {
            args.extend(["--seed".into(), seed.to_string()]);
        }
    }
    args.extend(["--port".into(), port.to_string()]);
    args.push(
        if spec.friends_only {
            "--whitelist"
        } else {
            "--no-whitelist"
        }
        .into(),
    );
    if !spec.check_accounts {
        args.push("--offline".into());
    }
    for p in &spec.players {
        args.extend(["--player".into(), p.clone()]);
    }
    if let Some(first) = spec.players.first() {
        args.extend(["--op".into(), first.clone()]);
    }
    args
}

fn resources_pair(resources: &Path) -> String {
    format!("engine.resources={}", resources.to_string_lossy())
}

/// The `KEY=VALUE` pairs that finish a new server through `horizon-server config set`.
pub fn settings_pairs(spec: &NewServer, resources: Option<&Path>, panel_port: u16) -> Vec<String> {
    let mut pairs = vec![
        format!("world.game_mode={}", spec.game_mode),
        format!("world.difficulty={}", spec.difficulty),
        format!("server.max_players={}", spec.max_players),
        format!("server.motd={}", spec.name.trim()),
        format!("panel.bind=127.0.0.1:{panel_port}"),
    ];
    if let Some(r) = resources {
        pairs.push(resources_pair(r));
    }
    pairs
}

/// Settings the Settings tab may change, as `KEY=VALUE` pairs. Anything else is refused.
pub fn settings_changes(changes: &Value) -> Result<Vec<String>, String> {
    let object = changes
        .as_object()
        .ok_or("Nothing to change: the settings come as an object.")?;
    if object.is_empty() {
        return Err("Nothing to change.".into());
    }
    let mut pairs = Vec::new();
    for (key, value) in object {
        let pair = match key.as_str() {
            "gameMode" => {
                let v = value.as_str().unwrap_or_default();
                if !GAME_MODES.contains(&v) {
                    return Err(format!("Unknown game mode: {v}"));
                }
                format!("world.game_mode={v}")
            }
            "difficulty" => {
                let v = value.as_str().unwrap_or_default();
                if !DIFFICULTIES.contains(&v) {
                    return Err(format!("Unknown difficulty: {v}"));
                }
                format!("world.difficulty={v}")
            }
            "maxPlayers" => {
                let n = value.as_u64().unwrap_or(0);
                if !(1..=1000).contains(&n) {
                    return Err("Max players must be from 1 to 1000.".into());
                }
                format!("server.max_players={n}")
            }
            "motd" => {
                let v = value.as_str().unwrap_or_default().trim();
                if v.is_empty() || v.chars().count() > 48 || v.chars().any(char::is_control) {
                    return Err("The name can be at most 48 characters, on one line.".into());
                }
                format!("server.motd={v}")
            }
            other => return Err(format!("{other} can't be changed here.")),
        };
        pairs.push(pair);
    }
    Ok(pairs)
}

/// The `horizon-server` console argument list: a command (`cmd`, a leading `/` dropped), or the
/// last log lines when the command is empty.
pub fn console_args(command: &str, lines: usize) -> Result<Vec<String>, String> {
    let line = command.trim();
    if line.is_empty() {
        return Ok(vec!["logs".into(), "-n".into(), lines.to_string()]);
    }
    let line = line.strip_prefix('/').unwrap_or(line).trim();
    if line.is_empty() {
        return Err("Type a console command, for example list.".into());
    }
    if line.len() > 1000 || line.chars().any(char::is_control) {
        return Err("One command per line, at most 1000 characters.".into());
    }
    Ok(vec!["cmd".into(), line.to_string()])
}

/// The link `horizon-server panel` prints (a one-time login link).
pub fn parse_panel_url(output: &str) -> Option<String> {
    output
        .split_whitespace()
        .find(|w| w.starts_with("http://") || w.starts_with("https://"))
        .map(|w| w.trim_end_matches(['.', ',', ')']).to_string())
}

/// What `horizon-server` said when it failed: its own `horizon-server: ...` line, else the last line.
pub fn explain_failure(stdout: &str, stderr: &str) -> String {
    let both = format!("{stdout}\n{stderr}");
    both.lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix("horizon-server: "))
        .map(str::to_string)
        .or_else(|| {
            both.lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .map(|l| l.trim().to_string())
        })
        .map(|m| {
            let mut c = m.chars();
            match c.next() {
                Some(f) => f.to_uppercase().chain(c).collect(),
                None => String::new(),
            }
        })
        .unwrap_or_else(|| "horizon-server failed without saying why.".into())
}

/// `host` or `host:port` (the default game port is left out, as a friend types it).
pub fn host_port(host: &str, port: u16) -> String {
    if port == DEFAULT_GAME_PORT {
        host.to_string()
    } else {
        format!("{host}:{port}")
    }
}

/// The first port from `from` that nobody listens on and that isn't in `taken`.
pub fn pick_port(from: u16, taken: &[u16]) -> u16 {
    (from..=u16::MAX)
        .find(|p| !taken.contains(p) && TcpListener::bind(("0.0.0.0", *p)).is_ok())
        .unwrap_or(from)
}

/// A new folder under `root` for a server called `name` (`name`, then `name-2`, ...).
pub fn new_folder(root: &Path, name: &str) -> PathBuf {
    let base = slug(name);
    let mut dir = root.join(&base);
    let mut n = 2;
    while dir.exists() {
        dir = root.join(format!("{base}-{n}"));
        n += 1;
    }
    dir
}

/// Reads Tailscale's `status --json`. `port` is the game port the address is for.
pub fn parse_tailscale(v: &Value, port: u16) -> Tailscale {
    let backend = v["BackendState"].as_str().unwrap_or_default();
    match backend {
        "Running" => {
            let me = &v["Self"];
            let ips: Vec<String> = me["TailscaleIPs"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|ip| ip.as_str().map(str::to_string))
                .collect();
            let dns = me["DNSName"]
                .as_str()
                .unwrap_or_default()
                .trim_end_matches('.')
                .to_string();
            let tailnet = &v["CurrentTailnet"];
            let magic_dns = tailnet["MagicDNSEnabled"].as_bool().unwrap_or(false);
            let ipv4 = ips.iter().find(|ip| !ip.contains(':')).cloned();
            let host = if magic_dns && !dns.is_empty() {
                Some(dns.clone())
            } else {
                ipv4.clone()
            };
            Tailscale {
                installed: true,
                state: "running".into(),
                message: "Connected to your tailnet.".into(),
                host: me["HostName"].as_str().map(str::to_string),
                dns_name: (!dns.is_empty()).then_some(dns),
                ipv4,
                ips,
                tailnet: tailnet["Name"].as_str().map(str::to_string),
                magic_dns,
                address: host.map(|h| host_port(&h, port)),
                auth_url: None,
            }
        }
        "NeedsLogin" | "NeedsMachineAuth" | "NoState" => Tailscale {
            installed: true,
            state: "signedOut".into(),
            message: "Tailscale is installed but this computer isn't signed in yet. Sign in from the Tailscale app.".into(),
            auth_url: v["AuthURL"]
                .as_str()
                .filter(|u| u.starts_with("https://"))
                .map(str::to_string),
            ..Tailscale::default()
        },
        "Stopped" => Tailscale::off(true, "Tailscale is switched off. Turn it on in the Tailscale app."),
        "" => Tailscale::off(true, "Tailscale isn't answering."),
        other => Tailscale::off(true, &format!("Tailscale is {}.", other.to_lowercase())),
    }
}

// ----- Tailscale ---------------------------------------------------------------------------------

/// This computer on Tailscale: whether it is installed and signed in, and its name and addresses.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Tailscale {
    pub installed: bool,
    /// `missing`, `off`, `signedOut` or `running`.
    pub state: String,
    pub message: String,
    pub auth_url: Option<String>,
    pub host: Option<String>,
    pub dns_name: Option<String>,
    pub ipv4: Option<String>,
    pub ips: Vec<String>,
    pub tailnet: Option<String>,
    pub magic_dns: bool,
    /// What a friend types: the MagicDNS name (or the IPv4 address), with the port when it isn't 25565.
    pub address: Option<String>,
}

impl Tailscale {
    fn off(installed: bool, message: &str) -> Self {
        Self {
            installed,
            state: "off".into(),
            message: message.into(),
            ..Self::default()
        }
    }
}

fn tailscale_cli() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "tailscale.exe"
    } else {
        "tailscale"
    };
    let mut places: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).map(|d| d.join(name)).collect())
        .unwrap_or_default();
    if cfg!(windows) {
        places.push(PathBuf::from(r"C:\Program Files\Tailscale\tailscale.exe"));
    } else if cfg!(target_os = "macos") {
        places.push(PathBuf::from(
            "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
        ));
        places.push(PathBuf::from("/opt/homebrew/bin/tailscale"));
        places.push(PathBuf::from("/usr/local/bin/tailscale"));
    } else {
        places.push(PathBuf::from("/usr/bin/tailscale"));
        places.push(PathBuf::from("/usr/local/bin/tailscale"));
    }
    places.into_iter().find(|p| p.is_file())
}

fn tailscale_status(port: u16) -> Tailscale {
    let Some(cli) = tailscale_cli() else {
        return Tailscale {
            state: "missing".into(),
            message: "Tailscale isn't installed on this computer. Install it from tailscale.com, then sign in.".into(),
            ..Tailscale::default()
        };
    };
    let mut cmd = Command::new(&cli);
    cmd.args(["status", "--json"]).stdin(Stdio::null());
    hide_window(&mut cmd);
    match cmd.output() {
        Err(e) => Tailscale::off(true, &format!("Couldn't ask Tailscale: {e}")),
        Ok(out) => match serde_json::from_slice::<Value>(&out.stdout) {
            Ok(v) if v.is_object() => parse_tailscale(&v, port),
            _ => {
                let err = String::from_utf8_lossy(&out.stderr);
                let line = err.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
                let message = if line.trim().is_empty() {
                    "Tailscale isn't running.".to_string()
                } else {
                    line.trim().to_string()
                };
                Tailscale::off(true, &message)
            }
        },
    }
}

/// This computer's LAN address. No packet is sent: the system only picks the interface it would use.
fn lan_address() -> Option<std::net::IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

// ----- Running horizon-server --------------------------------------------------------------------

fn hide_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

/// Runs `horizon-server` with `args` to its end: its output, or what it said went wrong.
fn run_program(program: &Path, args: &[String]) -> Result<String, String> {
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null());
    hide_window(&mut cmd);
    let out = cmd
        .output()
        .map_err(|e| format!("Couldn't run horizon-server: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        Ok(stdout)
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        Err(explain_failure(&stdout, &stderr))
    }
}

/// The `horizon-server` program of the installed Horizon build (the one Play uses).
fn installed_program(state: &AppState) -> Result<PathBuf, String> {
    let layout = super::launchers::horizon_layout(state);
    let mut install: InstallState = std::fs::read_to_string(layout.state_file())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    install.normalize();
    let build = install
        .play_build()
        .ok_or_else(|| NOT_INSTALLED.to_string())?;
    let program = layout.build_dir(&build.id).join(PROGRAM);
    if program.is_file() {
        Ok(program)
    } else {
        Err(NOT_INSTALLED.to_string())
    }
}

fn servers_root(state: &AppState) -> PathBuf {
    super::launchers::horizon_layout(state).root.join("servers")
}

/// A server's folder, from the id the UI sends. The id must be exactly the name of
/// an existing server folder: joining it onto the path would let Windows read
/// `name.` or `name ` as `name`.
fn server_dir(root: &Path, id: &str) -> Result<PathBuf, String> {
    server_dirs(root)
        .into_iter()
        .find(|dir| id_of(dir) == id)
        .ok_or_else(|| format!("There is no server called {id}."))
}

fn id_of(dir: &Path) -> String {
    dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn server_dirs(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join("server.toml").is_file())
        .collect();
    dirs.sort();
    dirs
}

fn status_of(program: &Path, dir: &Path) -> Status {
    run_program(program, &server_args(dir, &["status", "--json"]))
        .ok()
        .and_then(|out| serde_json::from_str::<Value>(out.trim()).ok())
        .map(|v| Status::parse(&v))
        .unwrap_or_else(Status::stopped)
}

fn config_of(program: &Path, dir: &Path) -> Option<Value> {
    let out = run_program(program, &server_args(dir, &["config", "--json"])).ok()?;
    serde_json::from_str(out.trim()).ok()
}

fn summary_of(id: &str, dir: &Path, program: Option<&Path>) -> ServerSummary {
    let (status, settings) = match program {
        Some(p) => (
            status_of(p, dir),
            config_of(p, dir)
                .map(|c| settings_of(&c))
                .unwrap_or_default(),
        ),
        None => (Status::stopped(), Settings::default()),
    };
    summary(id, dir, &status, &settings)
}

/// Ports the other servers already use: their game port and their panel.
fn ports_taken(root: &Path, program: &Path) -> Vec<u16> {
    let mut out = Vec::new();
    for dir in server_dirs(root) {
        if let Some(config) = config_of(program, &dir) {
            let settings = settings_of(&config);
            out.extend(settings.port);
            out.extend(
                settings
                    .panel_bind
                    .as_deref()
                    .and_then(|b| b.rsplit_once(':'))
                    .and_then(|(_, p)| p.parse::<u16>().ok()),
            );
        }
    }
    out
}

fn list_blocking(root: &Path, program: Option<&Path>, lan: Option<&str>) -> Vec<ServerSummary> {
    let mut out: Vec<ServerSummary> = server_dirs(root)
        .iter()
        .map(|dir| summary_of(&id_of(dir), dir, program))
        .collect();
    for s in &mut out {
        s.address = lan.map(|ip| host_port(ip, s.port.unwrap_or(DEFAULT_GAME_PORT)));
    }
    out.sort_by_key(|s| s.name.to_lowercase());
    out
}

/// Copies a world folder, without the lock file a running game holds.
fn copy_world(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == "session.lock" {
            continue;
        }
        let target = to.join(&name);
        if entry.file_type()?.is_dir() {
            copy_world(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Creates the folder, the world, `init` and the settings. Anything that fails removes the folder.
fn create_blocking(
    root: &Path,
    program: &Path,
    resources: Option<&Path>,
    spec: &NewServer,
) -> Result<ServerSummary, String> {
    std::fs::create_dir_all(root).map_err(|e| format!("Couldn't make the servers folder: {e}"))?;
    let dir = new_folder(root, &spec.name);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't make the server's folder: {e}"))?;
    let undo = |message: String| {
        let _ = std::fs::remove_dir_all(&dir);
        message
    };
    let world = match &spec.world {
        WorldSource::New { .. } => "world".to_string(),
        WorldSource::Copy(from) => {
            let world = from
                .file_name()
                .map(|n| slug(&n.to_string_lossy()))
                .unwrap_or_else(|| "world".into());
            copy_world(from, &dir.join(&world))
                .map_err(|e| undo(format!("Couldn't copy the world: {e}")))?;
            world
        }
    };
    let taken = ports_taken(root, program);
    let port = pick_port(DEFAULT_GAME_PORT, &taken);
    let mut taken_with_port = taken;
    taken_with_port.push(port);
    let panel = pick_port(DEFAULT_PANEL_PORT, &taken_with_port);

    run_program(program, &server_args(&dir, &init_args(spec, &world, port))).map_err(&undo)?;
    let mut settings = vec!["config".to_string(), "set".to_string()];
    settings.extend(settings_pairs(spec, resources, panel));
    run_program(program, &server_args(&dir, &settings)).map_err(undo)?;
    Ok(summary_of(&id_of(&dir), &dir, Some(program)))
}

fn server_action_blocking(
    program: &Path,
    dir: &Path,
    action: &str,
    args: &Value,
) -> Result<Value, String> {
    match action {
        "start" | "stop" | "restart" => {
            // After an update the server may still point at the old build's
            // game files, which can be another Minecraft version.
            if action != "stop" {
                if let Some(resources) = program.parent().and_then(hz::resources_dir) {
                    let mut cmd = vec!["config".to_string(), "set".to_string()];
                    cmd.push(resources_pair(&resources));
                    run_program(program, &server_args(dir, &cmd))?;
                }
            }
            run_program(program, &server_args(dir, &[action]))?;
            Ok(json!({ "server": summary_of(&id_of(dir), dir, Some(program)) }))
        }
        "panel" => {
            let out = run_program(program, &server_args(dir, &["panel"]))?;
            let url = parse_panel_url(&out)
                .ok_or_else(|| "horizon-server gave no panel link.".to_string())?;
            Ok(json!({ "url": url }))
        }
        "backup" => {
            let out = run_program(program, &server_args(dir, &["backup"]))?;
            let message = out
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or_default()
                .trim()
                .to_string();
            Ok(json!({ "message": message }))
        }
        "backups" => {
            let out = run_program(program, &server_args(dir, &["backups", "--json"]))?;
            let backups: Value = serde_json::from_str(out.trim())
                .map_err(|e| format!("Couldn't read the backups: {e}"))?;
            Ok(json!({ "backups": backups }))
        }
        "settings" => {
            let config = config_of(program, dir)
                .ok_or_else(|| "Couldn't read the server's settings.".to_string())?;
            Ok(json!({ "settings": settings_of(&config) }))
        }
        "setSettings" => {
            let pairs = settings_changes(&args["changes"])?;
            let mut cmd = vec!["config".to_string(), "set".to_string()];
            cmd.extend(pairs);
            run_program(program, &server_args(dir, &cmd))?;
            let config = config_of(program, dir)
                .ok_or_else(|| "Couldn't read the server's settings.".to_string())?;
            Ok(json!({ "settings": settings_of(&config) }))
        }
        other => Err(format!("Unknown server action: {other}")),
    }
}

// ----- Commands ----------------------------------------------------------------------------------

/// All servers in the Glacier servers folder, with their live state, plus whether Horizon's
/// server program is installed. Args: none.
#[tauri::command]
pub async fn horizon_servers_list(
    state: State<'_, AppState>,
    args: Value,
) -> Result<Value, String> {
    let _ = args;
    let root = servers_root(&state);
    let program = installed_program(&state);
    let lan = lan_address().map(|ip| ip.to_string());
    let (installed, install_message, program_path) = match &program {
        Ok(p) => (true, None, Some(p.to_string_lossy().into_owned())),
        Err(e) => (false, Some(e.clone()), None),
    };
    let program = program.ok();
    let lan_for_list = lan.clone();
    let servers = tokio::task::spawn_blocking(move || {
        list_blocking(&root, program.as_deref(), lan_for_list.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "installed": installed,
        "installMessage": install_message,
        "programPath": program_path,
        "lanAddress": lan,
        "servers": servers,
    }))
}

/// Creates a server. Args: `name`, `world` ("new" or "copy"), `seed`, `copyFrom` (a world folder),
/// `gameMode`, `difficulty`, `maxPlayers`, `friendsOnly` (default true), `checkAccounts` (default
/// true), `players` (names, who may join and the first becomes an operator), and `eula` (must be
/// true: the user agreed in the UI).
#[tauri::command]
pub async fn horizon_server_create(
    state: State<'_, AppState>,
    args: Value,
) -> Result<Value, String> {
    let spec = parse_new_server(&args)?;
    validate_new(&spec)?;
    let program = installed_program(&state)?;
    let resources = program.parent().and_then(hz::resources_dir);
    let root = servers_root(&state);
    let server = tokio::task::spawn_blocking(move || {
        create_blocking(&root, &program, resources.as_deref(), &spec)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(json!({ "server": server }))
}

/// Acts on one server. Args: `id`, `action`: `start`, `stop`, `restart` (returns `server`), `panel`
/// (returns `url`, the one-time web panel link), `backup` (back up now), `backups` (list),
/// `settings` (read), `setSettings` (with `changes`: gameMode, difficulty, maxPlayers, motd).
#[tauri::command]
pub async fn horizon_server_action(
    state: State<'_, AppState>,
    args: Value,
) -> Result<Value, String> {
    let id = args["id"].as_str().unwrap_or_default().to_string();
    let action = args["action"].as_str().unwrap_or_default().to_string();
    let program = installed_program(&state)?;
    let dir = server_dir(&servers_root(&state), &id)?;
    tokio::task::spawn_blocking(move || server_action_blocking(&program, &dir, &action, &args))
        .await
        .map_err(|e| e.to_string())?
}

/// The console of one server. Args: `id`, `command` (sent to the running server; empty returns
/// the last log lines instead) and `lines` (how many log lines, default 200). Returns `lines`.
#[tauri::command]
pub async fn horizon_server_console(
    state: State<'_, AppState>,
    args: Value,
) -> Result<Value, String> {
    let id = args["id"].as_str().unwrap_or_default().to_string();
    let command = args["command"].as_str().unwrap_or_default().to_string();
    let lines = args["lines"].as_u64().unwrap_or(200).clamp(1, 1000) as usize;
    let argv = console_args(&command, lines)?;
    let program = installed_program(&state)?;
    let dir = server_dir(&servers_root(&state), &id)?;
    let out = tokio::task::spawn_blocking(move || run_program(&program, &server_args(&dir, &argv)))
        .await
        .map_err(|e| e.to_string())??;
    let lines: Vec<String> = out.lines().map(|l| l.trim_end().to_string()).collect();
    Ok(json!({ "lines": lines }))
}

/// This computer on Tailscale. Args: `port` (the game port the address is for, default 25565).
#[tauri::command]
pub async fn horizon_tailscale_status(args: Value) -> Result<Value, String> {
    let port = args["port"]
        .as_u64()
        .and_then(|p| u16::try_from(p).ok())
        .filter(|p| *p != 0)
        .unwrap_or(DEFAULT_GAME_PORT);
    let info = tokio::task::spawn_blocking(move || tailscale_status(port))
        .await
        .map_err(|e| e.to_string())?;
    serde_json::to_value(info).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> NewServer {
        NewServer {
            name: "Friends SMP".into(),
            world: WorldSource::New {
                seed: " 12345 ".into(),
            },
            game_mode: "survival".into(),
            difficulty: "hard".into(),
            max_players: 8,
            friends_only: true,
            check_accounts: true,
            players: vec!["Alex".into(), "Steve_99".into()],
            eula: true,
        }
    }

    fn has_pair(args: &[String], flag: &str, value: &str) -> bool {
        args.windows(2).any(|w| w[0] == flag && w[1] == value)
    }

    #[test]
    fn server_dir_takes_only_the_exact_name_of_a_server() {
        let tmp = std::env::temp_dir().join(format!("glacier-hzsrv-{}", std::process::id()));
        let root = tmp.join("servers");
        std::fs::create_dir_all(root.join("friends")).unwrap();
        std::fs::write(root.join("friends").join("server.toml"), "").unwrap();
        std::fs::write(tmp.join("server.toml"), "").unwrap();
        assert_eq!(server_dir(&root, "friends").unwrap(), root.join("friends"));
        for bad in [
            "",
            ".",
            "..",
            "friends.",
            "friends ",
            "Other",
            "../servers/friends",
        ] {
            assert!(server_dir(&root, bad).is_err(), "{bad:?}");
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn slug_makes_folder_names() {
        assert_eq!(slug("My Server!"), "my-server");
        assert_eq!(slug("  --a__b  "), "a-b");
        assert_eq!(slug("Серверы"), "server");
        assert_eq!(slug(""), "server");
    }

    #[test]
    fn player_names_follow_minecraft_rules() {
        assert!(valid_player_name("Alex_99"));
        assert!(!valid_player_name(""));
        assert!(!valid_player_name("-rf"));
        assert!(!valid_player_name("seventeen_chars_x"));
        assert!(!valid_player_name("a b"));
    }

    #[test]
    fn server_args_put_dir_first() {
        let args = server_args(Path::new("C:/x/servers/a"), &["start"]);
        assert_eq!(args, vec!["--dir", "C:/x/servers/a", "start"]);
    }

    #[test]
    fn init_args_friends_only_with_players_and_op() {
        let args = init_args(&spec(), "world", 25570);
        assert_eq!(args[0], "init");
        assert!(args.contains(&"--yes".to_string()));
        assert!(args.contains(&"--eula".to_string()));
        assert!(has_pair(&args, "--world", "world"));
        assert!(has_pair(&args, "--seed", "12345"));
        assert!(has_pair(&args, "--port", "25570"));
        assert!(args.contains(&"--whitelist".to_string()));
        assert!(!args.contains(&"--no-whitelist".to_string()));
        assert!(!args.contains(&"--offline".to_string()));
        assert!(has_pair(&args, "--player", "Alex"));
        assert!(has_pair(&args, "--player", "Steve_99"));
        assert!(has_pair(&args, "--op", "Alex"));
    }

    #[test]
    fn init_args_open_offline_and_no_eula_when_not_agreed() {
        let mut s = spec();
        s.friends_only = false;
        s.check_accounts = false;
        s.eula = false;
        s.players.clear();
        let args = init_args(&s, "world", 25565);
        assert!(args.contains(&"--no-whitelist".to_string()));
        assert!(args.contains(&"--offline".to_string()));
        assert!(!args.contains(&"--eula".to_string()));
        assert!(!args.contains(&"--op".to_string()));
    }

    #[test]
    fn init_args_copy_has_no_seed() {
        let mut s = spec();
        s.world = WorldSource::Copy(PathBuf::from("C:/saves/My World"));
        let args = init_args(&s, "my-world", 25565);
        assert!(!args.contains(&"--seed".to_string()));
        assert!(has_pair(&args, "--world", "my-world"));
    }

    #[test]
    fn settings_pairs_cover_the_create_form() {
        let pairs = settings_pairs(
            &spec(),
            Some(Path::new("C:/b/.local/horizon-client/26.3")),
            8131,
        );
        assert!(pairs.contains(&"world.game_mode=survival".to_string()));
        assert!(pairs.contains(&"world.difficulty=hard".to_string()));
        assert!(pairs.contains(&"server.max_players=8".to_string()));
        assert!(pairs.contains(&"server.motd=Friends SMP".to_string()));
        assert!(pairs.contains(&"panel.bind=127.0.0.1:8131".to_string()));
        assert!(pairs
            .iter()
            .any(|p| p.starts_with("engine.resources=C:/b/.local/horizon-client/26.3")));
        let no_resources = settings_pairs(&spec(), None, 8131);
        assert!(!no_resources
            .iter()
            .any(|p| p.starts_with("engine.resources")));
    }

    #[test]
    fn validation_refuses_without_eula_and_bad_values() {
        let mut s = spec();
        s.eula = false;
        assert!(validate_new(&s).is_err());
        let mut s = spec();
        s.game_mode = "hardcore-ish".into();
        assert!(validate_new(&s).unwrap_err().contains("game mode"));
        let mut s = spec();
        s.max_players = 0;
        assert!(validate_new(&s).is_err());
        let mut s = spec();
        s.players = vec!["bad name".into()];
        assert!(validate_new(&s).is_err());
        assert!(validate_new(&spec()).is_ok());
    }

    #[test]
    fn validation_checks_copied_world_has_level_dat() {
        let dir = std::env::temp_dir().join(format!("glacier-hs-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = spec();
        s.world = WorldSource::Copy(dir.clone());
        assert!(validate_new(&s).unwrap_err().contains("level.dat"));
        std::fs::write(dir.join("level.dat"), b"x").unwrap();
        assert!(validate_new(&s).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_new_server_applies_form_defaults() {
        let s = parse_new_server(&json!({
            "name": "  Home  ",
            "eula": true,
            "players": [" Alex ", "", 5],
        }))
        .unwrap();
        assert_eq!(s.name, "Home");
        assert_eq!(s.game_mode, "survival");
        assert_eq!(s.difficulty, "normal");
        assert_eq!(s.max_players, 10);
        assert!(s.friends_only);
        assert!(s.check_accounts);
        assert_eq!(s.players, vec!["Alex".to_string()]);
        assert!(s.eula);
        assert!(!parse_new_server(&json!({ "name": "x" })).unwrap().eula);
        assert!(parse_new_server(&json!({ "world": "copy" })).is_err());
    }

    #[test]
    fn settings_changes_only_allow_known_keys() {
        let pairs = settings_changes(&json!({ "difficulty": "easy", "maxPlayers": 4 })).unwrap();
        assert!(pairs.contains(&"world.difficulty=easy".to_string()));
        assert!(pairs.contains(&"server.max_players=4".to_string()));
        assert!(settings_changes(&json!({ "panel.bind": "0.0.0.0:1" })).is_err());
        assert!(settings_changes(&json!({ "gameMode": "nope" })).is_err());
        assert!(settings_changes(&json!({})).is_err());
    }

    #[test]
    fn console_args_send_commands_and_read_logs() {
        assert_eq!(
            console_args("  /say hi  ", 50).unwrap(),
            vec!["cmd", "say hi"]
        );
        assert_eq!(console_args("", 50).unwrap(), vec!["logs", "-n", "50"]);
        assert!(console_args("/", 50).is_err());
        assert!(console_args("list\nstop", 50).is_err());
    }

    #[test]
    fn status_reads_the_supervisor_json() {
        let running = Status::parse(&json!({
            "phase": "running",
            "engine_uptime_seconds": 90,
            "crashes": 1,
            "last_crash": "2026-11-01",
            "sample": {
                "rss_bytes": 1500000000u64,
                "cpu_percent": 3.5,
                "game": {
                    "tps": 19.8,
                    "mspt": { "average": 4.2 },
                    "max_players": 8,
                    "paused": false,
                    "players": [{ "name": "Alex", "uuid": "u-1", "ping": 12 }]
                }
            },
            "update": { "available": "v2" }
        }));
        assert!(running.running());
        assert_eq!(running.tps, Some(19.8));
        assert_eq!(running.mspt, Some(4.2));
        assert_eq!(running.players.len(), 1);
        assert_eq!(running.players[0].name, "Alex");
        assert_eq!(running.max_players, Some(8));
        assert_eq!(running.update_available.as_deref(), Some("v2"));
        let stopped = Status::parse(&json!({ "phase": "stopped" }));
        assert!(!stopped.running());
        assert!(stopped.players.is_empty());
    }

    #[test]
    fn settings_of_keeps_only_the_shown_keys() {
        let config = json!({
            "server": { "motd": "Hi", "port": 25566, "max_players": 6, "whitelist": true, "online_mode": true },
            "world": { "game_mode": "creative", "difficulty": "peaceful", "name": "world" },
            "panel": { "bind": "127.0.0.1:8131" },
            "api": { "token": "secret-token-value" }
        });
        let s = settings_of(&config);
        assert_eq!(s.motd.as_deref(), Some("Hi"));
        assert_eq!(s.port, Some(25566));
        assert_eq!(s.whitelist, Some(true));
        assert_eq!(s.game_mode.as_deref(), Some("creative"));
        assert_eq!(s.panel_bind.as_deref(), Some("127.0.0.1:8131"));
        let text = serde_json::to_string(&s).unwrap();
        assert!(!text.contains("secret-token-value"));
    }

    #[test]
    fn panel_link_is_found_in_the_output() {
        let out = "Open this link in your browser (it works once, for 10 minutes):\n  http://127.0.0.1:8130/login?t=abc\nFrom another computer:";
        assert_eq!(
            parse_panel_url(out).as_deref(),
            Some("http://127.0.0.1:8130/login?t=abc")
        );
        assert_eq!(parse_panel_url("no link here"), None);
    }

    #[test]
    fn failure_message_prefers_horizon_server_line() {
        assert_eq!(
            explain_failure("", "some noise\nhorizon-server: no world named x\n"),
            "No world named x"
        );
        assert_eq!(
            explain_failure("", ""),
            "horizon-server failed without saying why."
        );
    }

    #[test]
    fn tailscale_running_gives_name_and_address() {
        let v = json!({
            "BackendState": "Running",
            "Self": {
                "HostName": "pc",
                "DNSName": "pc.tail1234.ts.net.",
                "TailscaleIPs": ["100.64.0.5", "fd7a::5"]
            },
            "CurrentTailnet": { "Name": "me@example.com", "MagicDNSEnabled": true }
        });
        let t = parse_tailscale(&v, 25565);
        assert!(t.installed);
        assert_eq!(t.state, "running");
        assert_eq!(t.dns_name.as_deref(), Some("pc.tail1234.ts.net"));
        assert_eq!(t.ipv4.as_deref(), Some("100.64.0.5"));
        assert_eq!(t.address.as_deref(), Some("pc.tail1234.ts.net"));
        assert!(t.magic_dns);
        let t = parse_tailscale(&v, 25566);
        assert_eq!(t.address.as_deref(), Some("pc.tail1234.ts.net:25566"));
    }

    #[test]
    fn tailscale_signed_out_and_off_states() {
        let login = parse_tailscale(
            &json!({ "BackendState": "NeedsLogin", "AuthURL": "https://login.tailscale.com/a/1" }),
            25565,
        );
        assert_eq!(login.state, "signedOut");
        assert_eq!(
            login.auth_url.as_deref(),
            Some("https://login.tailscale.com/a/1")
        );
        let bad = parse_tailscale(
            &json!({ "BackendState": "NeedsLogin", "AuthURL": "javascript:alert(1)" }),
            25565,
        );
        assert_eq!(bad.auth_url, None);
        let stopped = parse_tailscale(&json!({ "BackendState": "Stopped" }), 25565);
        assert_eq!(stopped.state, "off");
        assert!(stopped.installed);
    }

    #[test]
    fn host_port_leaves_out_the_default_port() {
        assert_eq!(host_port("192.168.1.2", 25565), "192.168.1.2");
        assert_eq!(host_port("192.168.1.2", 25570), "192.168.1.2:25570");
    }

    #[test]
    fn pick_port_skips_taken_ports() {
        let p = pick_port(40000, &[40000, 40001]);
        assert!(p >= 40002);
    }

    #[test]
    fn new_folder_adds_a_number_when_taken() {
        let root = std::env::temp_dir().join(format!("glacier-hs-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("my-server")).unwrap();
        assert_eq!(new_folder(&root, "My Server"), root.join("my-server-2"));
        assert_eq!(new_folder(&root, "Fresh"), root.join("fresh"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
