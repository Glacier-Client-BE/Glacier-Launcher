//! Glacier Games, our own games. The work is in `gl-games`; this finds the
//! paths, starts the program and talks to the window.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use gl_download::TextCache;
use gl_games::catalog::{self, Game};
use gl_games::release::{self, Release};
use gl_games::store::{self, Installed, LastExit, Paths, Source, Version};
use gl_games::{mods, packs, saves, settings_file};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::state::AppState;

const PROCESS_EVENT: &str = "java-process-changed";
/// How long a release list is good for.
const CHECK_EVERY: Duration = Duration::from_secs(10 * 60);

/// Games with a step (install, restore, start) under way.
static BUSY: LazyLock<Mutex<HashSet<&'static str>>> = LazyLock::new(Default::default);
/// When each release address was last asked, and what went wrong.
static CHECKED: LazyLock<Mutex<Checked>> = LazyLock::new(Default::default);
type Checked = HashMap<String, (Instant, Option<String>)>;

struct Busy(&'static str);

impl Busy {
    fn take(game: &'static Game) -> Result<Self, String> {
        BUSY.lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(&game.id)
            .then_some(Self(&game.id))
            .ok_or_else(|| format!("{} is busy with another step.", game.name))
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(self.0);
    }
}

fn root() -> PathBuf {
    gl_settings::launcher_root()
}

fn cache() -> PathBuf {
    root().join("cache")
}

fn open(id: &str) -> Result<(&'static Game, Paths), String> {
    let game = catalog::find(id)?;
    let appdata = std::env::var_os("APPDATA").ok_or("Windows did not say where AppData is.")?;
    let paths = Paths {
        root: root().join("games").join(&game.id),
        data: game.data_path(Path::new(&appdata))?,
    };
    Ok((game, paths))
}

fn process_key(game: &Game) -> String {
    format!("game:{}", game.id)
}

fn is_running(state: &AppState, game: &Game) -> bool {
    state.java_processes.pid_of(&process_key(game)).is_some()
}

/// For steps that change files the running game uses.
fn idle(state: &AppState, game: &'static Game) -> Result<Busy, String> {
    let busy = Busy::take(game)?;
    if is_running(state, game) {
        return Err(format!("Close {} first.", game.name));
    }
    Ok(busy)
}

/// Says that a step is over, however it went: the last `game-progress` event.
struct Finished(AppHandle, &'static Game);

impl Drop for Finished {
    fn drop(&mut self) {
        progress(&self.0, self.1, "Done", 100.0);
    }
}

/// A step that changes the installed game. Fields drop in order, so the game is
/// no longer busy when the window hears that it ended.
struct Step {
    _busy: Busy,
    _finished: Finished,
}

fn step(app: &AppHandle, state: &AppState, game: &'static Game) -> Result<Step, String> {
    Ok(Step {
        _busy: idle(state, game)?,
        _finished: Finished(app.clone(), game),
    })
}

fn current(paths: &Paths, game: &Game) -> Option<Installed> {
    let (state, _) = store::load_state(paths);
    store::installed(paths, game, state.current.as_deref())
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
}

// ---------------------------------------------------------------------------
// Releases and status
// ---------------------------------------------------------------------------

fn source_of(paths: &Paths, game: &Game) -> (String, bool) {
    match store::load_state(paths).0.release_index {
        Some(url) if !url.is_empty() => (url, false),
        _ => (game.release.index.clone(), true),
    }
}

/// The newest release, and why the list could not be fetched. Without a
/// connection the last copy is used. `force` skips the ten minute wait.
async fn latest(
    state: &AppState,
    game: &Game,
    url: &str,
    force: bool,
) -> (Option<Release>, Option<String>) {
    if url.is_empty() {
        return (None, None);
    }
    let copies = TextCache::new(cache());
    let recent = CHECKED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(url)
        .filter(|(at, _)| !force && at.elapsed() < CHECK_EVERY)
        .map(|(_, error)| error.clone())
        // The copy may have been cleaned away since.
        .filter(|error| error.is_some() || copies.get_stale(url).is_some());
    let error = match recent {
        Some(error) => error,
        None => {
            let error = fetch(state, game, url, &copies).await.err();
            CHECKED
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(url.to_string(), (Instant::now(), error.clone()));
            error
        }
    };
    let release = copies
        .get_stale(url)
        .and_then(|text| release::parse(&text, &game.id).ok());
    (release, error)
}

async fn fetch(state: &AppState, game: &Game, url: &str, copies: &TextCache) -> Result<(), String> {
    let offline = |e: reqwest::Error| format!("Couldn't look for updates: {e}");
    let text = state
        .http
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(offline)?
        .text()
        .await
        .map_err(offline)?;
    release::parse(&text, &game.id)?;
    copies
        .store(url, &text)
        .map_err(|e| format!("Couldn't keep the release list: {e}"))
}

#[derive(Serialize)]
pub struct Latest {
    version: String,
    date: Option<String>,
    notes: Vec<String>,
    size: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    game: String,
    installed: Option<Version>,
    previous: Option<Version>,
    latest: Option<Latest>,
    latest_error: Option<String>,
    update_available: bool,
    has_source: bool,
    busy: bool,
    running: bool,
    started_at: Option<u64>,
    data_dir: String,
    install_dir: Option<String>,
    playtime_seconds: i64,
    last_played: Option<String>,
    last_exit: Option<LastExit>,
    active_packs: usize,
    active_mods: usize,
    supports_packs: bool,
    supports_mods: bool,
    supports_no_mods: bool,
}

async fn status(state: &AppState, game: &'static Game, paths: &Paths, fresh: bool) -> Status {
    let (url, _) = source_of(paths, game);
    let (release, latest_error) = latest(state, game, &url, fresh).await;
    let (saved, _) = store::load_state(paths);
    let installed = store::installed(paths, game, saved.current.as_deref());
    let previous = store::installed(paths, game, saved.previous.as_deref());
    let version = installed.as_ref().map(Installed::info);
    // Newest first, so the first one is the last time it was played.
    let sessions: Vec<_> = super::logs::get_stats_summary(Some(1), Some(usize::MAX))
        .recent_sessions
        .into_iter()
        .filter(|s| s.edition == "glacier" && s.label == game.name)
        .collect();
    let key = process_key(game);
    let started_at = state
        .java_processes
        .list()
        .into_iter()
        .find(|p| p.instance_id == key)
        .map(|p| p.started_at);
    Status {
        game: game.id.clone(),
        update_available: matches!((&version, &release), (Some(v), Some(r)) if v.version != r.version),
        supports_packs: game.supports("packs")
            && version.as_ref().is_some_and(|v| v.pack_format.is_some()),
        supports_mods: game.supports("mods")
            && version.as_ref().is_some_and(|v| v.mod_api.is_some()),
        supports_no_mods: installed.as_ref().is_some_and(Installed::has_info),
        previous: previous.as_ref().map(Installed::info),
        installed: version,
        latest: release.map(|r| Latest {
            version: r.version,
            date: r.date,
            notes: r.notes,
            size: r.size,
        }),
        latest_error,
        has_source: !url.is_empty(),
        busy: BUSY
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(game.id.as_str()),
        running: started_at.is_some(),
        started_at,
        data_dir: paths.data.to_string_lossy().into_owned(),
        install_dir: installed.map(|i| i.dir.to_string_lossy().into_owned()),
        playtime_seconds: sessions.iter().map(|s| s.seconds).sum(),
        last_played: sessions.first().map(|s| s.started_at.clone()),
        last_exit: saved.last_exit,
        active_packs: packs::active(&paths.data).len(),
        active_mods: mods::order(&paths.data).iter().filter(|m| m.on).count(),
    }
}

#[tauri::command]
pub fn list_games() -> &'static [Game] {
    catalog::builtin()
}

#[tauri::command]
pub async fn get_game_status(
    state: State<'_, AppState>,
    game: String,
    fresh: Option<bool>,
) -> Result<Status, String> {
    let (game, paths) = open(&game)?;
    Ok(status(&state, game, &paths, fresh == Some(true)).await)
}

// ---------------------------------------------------------------------------
// Install
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize)]
struct Progress<'a> {
    game: &'a str,
    stage: &'a str,
    percent: f64,
}

fn progress(app: &AppHandle, game: &Game, stage: &str, percent: f64) {
    let _ = app.emit(
        "game-progress",
        Progress {
            game: &game.id,
            stage,
            percent,
        },
    );
}

/// Fetches and checks a release's zip.
async fn download(
    app: &AppHandle,
    state: &AppState,
    game: &'static Game,
    paths: &Paths,
    url: &str,
    release: &Release,
) -> Result<PathBuf, String> {
    let dest = paths.root.join("download").join(&release.name);
    if dest.exists() {
        std::fs::remove_file(&dest).map_err(|e| format!("Couldn't clear an old download: {e}"))?;
    }
    let url = release::file_url(url, &release.name)?;
    if !url.starts_with("https://") {
        return Err("Downloads have to come over https.".into());
    }
    let handle = state.downloads.submit(
        gl_download::DownloadRequest::new(url, &dest)
            .with_sha256(&release.sha256)
            .with_known_total_bytes(release.size)
            .with_label(format!("{} {}", game.name, release.version)),
    );
    let mut watch = handle.watch();
    let (window, size) = (app.clone(), release.size);
    let reporter = tauri::async_runtime::spawn(async move {
        let mut shown = -1.0;
        while watch.changed().await.is_ok() {
            let done = watch.borrow().downloaded_bytes;
            // The last step is unpacking, so the download stops at 90.
            let percent = (done.min(size) as f64 / size as f64 * 90.0).floor();
            if percent > shown {
                shown = percent;
                progress(&window, game, "Downloading", percent);
            }
        }
    });
    let outcome = handle.join().await;
    reporter.abort();
    outcome.map_err(|e| format!("Could not download {}: {e}", game.name))?;
    let (file, release) = (dest.clone(), release.clone());
    blocking(move || release::verify(&file, &release).map(|_| file)).await?;
    Ok(dest)
}

async fn install_latest(app: AppHandle, state: &AppState, id: &str) -> Result<Status, String> {
    let (game, paths) = open(id)?;
    let busy = step(&app, state, game)?;
    let (url, _) = source_of(&paths, game);
    if url.is_empty() {
        return Err(format!(
            "There is no download address for {} yet. Install it from a file.",
            game.name
        ));
    }
    let (release, error) = latest(state, game, &url, true).await;
    let release =
        release.ok_or_else(|| error.unwrap_or_else(|| "No release was found.".to_string()))?;
    let up_to_date = current(&paths, game)
        .is_some_and(|v| v.info().version == release.version && v.exe(game).is_file());
    if !up_to_date {
        let zip = download(&app, state, game, &paths, &url, &release).await?;
        progress(&app, game, "Unpacking", 92.0);
        let at = paths.clone();
        blocking(move || {
            let result = store::install(&at, game, Source::Release(&zip, &release));
            let _ = std::fs::remove_file(&zip);
            result
        })
        .await?;
    }
    drop(busy);
    Ok(status(state, game, &paths, false).await)
}

#[tauri::command]
pub async fn game_install(
    app: AppHandle,
    state: State<'_, AppState>,
    game: String,
) -> Result<Status, String> {
    install_latest(app, &state, &game).await
}

#[tauri::command]
pub async fn game_install_file(
    app: AppHandle,
    state: State<'_, AppState>,
    game: String,
    path: String,
) -> Result<Status, String> {
    let (game, paths) = open(&game)?;
    let busy = step(&app, &state, game)?;
    let source = PathBuf::from(path);
    if !source.exists() {
        return Err("That file is not there any more.".into());
    }
    progress(&app, game, "Unpacking", 10.0);
    let at = paths.clone();
    blocking(move || store::install(&at, game, Source::File(&source))).await?;
    drop(busy);
    Ok(status(&state, game, &paths, false).await)
}

#[tauri::command(async)]
pub fn game_rollback(
    app: AppHandle,
    state: State<'_, AppState>,
    game: String,
) -> Result<(), String> {
    let (game, paths) = open(&game)?;
    let _step = step(&app, &state, game)?;
    store::rollback(&paths, game)
}

#[tauri::command(async)]
pub fn game_uninstall(
    app: AppHandle,
    state: State<'_, AppState>,
    game: String,
) -> Result<(), String> {
    let (game, paths) = open(&game)?;
    let _step = step(&app, &state, game)?;
    store::uninstall(&paths)
}

#[tauri::command]
pub async fn game_repair(
    app: AppHandle,
    state: State<'_, AppState>,
    game: String,
) -> Result<store::Repair, String> {
    let (game, paths) = open(&game)?;
    let _step = step(&app, &state, game)?;
    let version =
        current(&paths, game).ok_or_else(|| format!("{} is not installed.", game.name))?;
    let checked = version.clone();
    let report = blocking(move || Ok(store::check(&checked))).await?;
    let Some(installed) = version.manifest.as_ref().map(|m| m.version.clone()) else {
        return Ok(report);
    };
    if report.damaged.is_empty() {
        return Ok(report);
    }
    // Only the very same release can give the files back.
    let (url, _) = source_of(&paths, game);
    let Some(release) = latest(&state, game, &url, true)
        .await
        .0
        .filter(|r| r.version == installed)
    else {
        return Ok(report);
    };
    let Ok(zip) = download(&app, &state, game, &paths, &url, &release).await else {
        return Ok(report);
    };
    blocking(move || {
        let result = store::repair_from(&paths, game, &version, &zip);
        let _ = std::fs::remove_file(&zip);
        result
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceInfo {
    url: String,
    built_in: bool,
}

#[tauri::command(async)]
pub fn get_game_source(game: String) -> Result<SourceInfo, String> {
    let (game, paths) = open(&game)?;
    let (url, built_in) = source_of(&paths, game);
    Ok(SourceInfo { url, built_in })
}

#[tauri::command(async)]
pub fn game_set_source(game: String, url: String) -> Result<(), String> {
    let (game, paths) = open(&game)?;
    let url = release::check_source(&url)?;
    let _busy = Busy::take(game)?;
    let (mut saved, _) = store::load_state(&paths);
    saved.release_index = (!url.is_empty()).then_some(url);
    store::save_state(&paths, &saved)
}

// ---------------------------------------------------------------------------
// Running
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize)]
struct ProcessPayload<'a> {
    instance_id: &'a str,
    status: &'a str,
    exit_code: Option<i32>,
}

fn log_file(paths: &Paths) -> PathBuf {
    paths.root.join("last-run.log")
}

fn keep_log(paths: &Paths, lines: &[String]) {
    // Only for reading later, so a failure to write it matters little.
    let _ = gl_persistence::write_atomic(&log_file(paths), &lines.join("\n"));
}

fn pump(
    stream: impl Read + Send + 'static,
    registry: gl_launch::ProcessRegistry,
    key: String,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut line = Vec::new();
        // Bytes, so that one odd character doesn't end the log.
        while reader.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
            registry.push_log_line(&key, String::from_utf8_lossy(&line).trim_end());
            line.clear();
        }
    })
}

/// Records how a run ended. Returns whether it was a crash; a game that was
/// stopped never is.
fn ended(
    app: &AppHandle,
    registry: &gl_launch::ProcessRegistry,
    paths: &Paths,
    (key, pid): (&str, u32),
    code: Option<i32>,
    no_mods: bool,
) -> bool {
    let running = registry.pid_of(key);
    // A newer run has taken the key: this one was stopped, and is old news.
    if running.is_some_and(|p| p != pid) {
        return false;
    }
    let mut stopped = true;
    if running.is_some() {
        keep_log(paths, &registry.get_log_buffer(key));
        registry.mark_ended(key, code);
        stopped = registry.last_run(key).is_none();
    }
    let crashed = !stopped && code != Some(0);
    let (mut saved, _) = store::load_state(paths);
    saved.last_exit = Some(LastExit {
        code: code.filter(|_| !stopped),
        crashed,
        no_mods,
    });
    if let Err(e) = store::save_state(paths, &saved) {
        log::warn!("{key}: {e}");
    }
    let _ = app.emit(
        PROCESS_EVENT,
        ProcessPayload {
            instance_id: key,
            status: "exited",
            exit_code: code,
        },
    );
    crashed
}

#[tauri::command]
pub async fn game_launch(
    app: AppHandle,
    state: State<'_, AppState>,
    game: String,
    no_mods: bool,
) -> Result<u32, String> {
    let (game, paths) = open(&game)?;
    let _busy = Busy::take(game)?;
    if is_running(&state, game) {
        return Err(format!("{} is already running.", game.name));
    }
    let version =
        current(&paths, game).ok_or_else(|| format!("{} is not installed.", game.name))?;
    let exe = version.exe(game);
    let folder = exe.parent().filter(|_| exe.is_file()).ok_or_else(|| {
        format!(
            "{}'s program is missing. Repair or reinstall it.",
            game.name
        )
    })?;
    // An older game would not understand the option.
    let no_mods = no_mods && version.has_info();

    let mut command = Command::new(&exe);
    command
        .args(no_mods.then_some("--no-mods"))
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("Could not start {}: {e}", game.name))?;
    let pid = child.id();
    let key = process_key(game);
    let registry = state.java_processes.clone();
    let _ = registry.register(&key, pid);
    let _ = app.emit(
        PROCESS_EVENT,
        ProcessPayload {
            instance_id: &key,
            status: "started",
            exit_code: None,
        },
    );
    let readers: Vec<_> = [
        child
            .stdout
            .take()
            .map(|s| pump(s, registry.clone(), key.clone())),
        child
            .stderr
            .take()
            .map(|s| pump(s, registry.clone(), key.clone())),
    ]
    .into_iter()
    .flatten()
    .collect();

    // A game that dies right away must not be reported as started.
    tokio::time::sleep(Duration::from_millis(2000)).await;
    if let Ok(Some(exit)) = child.try_wait() {
        for reader in readers {
            let _ = reader.join();
        }
        let last = registry
            .get_log_buffer(&key)
            .into_iter()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or_else(|| "no output".to_string());
        if ended(&app, &registry, &paths, (&key, pid), exit.code(), no_mods) {
            return Err(format!(
                "{} closed right after starting (exit code {}): {last}",
                game.name,
                exit.code().map_or("unknown".to_string(), |c| c.to_string())
            ));
        }
        return Ok(pid);
    }

    super::integrations::discord_playing_until_exit(
        &app,
        &key,
        pid,
        gl_integrations::discord::Game {
            edition: gl_integrations::discord::Edition::Glacier(&game.name),
            detail: version.info().version,
            place: None,
        },
        Some(game.name.clone()),
    );
    tauri::async_runtime::spawn_blocking(move || {
        let code = child.wait().ok().and_then(|s| s.code());
        for reader in readers {
            let _ = reader.join();
        }
        ended(&app, &registry, &paths, (&key, pid), code, no_mods);
    });
    Ok(pid)
}

#[tauri::command(async)]
pub fn game_stop(state: State<'_, AppState>, game: String) -> Result<(), String> {
    let (game, paths) = open(&game)?;
    let key = process_key(game);
    // Or an empty buffer would write over the log of the run that ended.
    if !is_running(&state, game) {
        return Err(format!("{} is not running.", game.name));
    }
    // The buffer goes with the entry.
    keep_log(&paths, &state.java_processes.get_log_buffer(&key));
    state.java_processes.kill(&key).map(|_| ())
}

#[tauri::command(async)]
pub fn get_game_log(state: State<'_, AppState>, game: String) -> Result<Vec<String>, String> {
    let (game, paths) = open(&game)?;
    if is_running(&state, game) {
        return Ok(state.java_processes.get_log_buffer(&process_key(game)));
    }
    let text = std::fs::read_to_string(log_file(&paths)).unwrap_or_default();
    Ok(text.lines().map(str::to_string).collect())
}

// ---------------------------------------------------------------------------
// Saves and settings
// ---------------------------------------------------------------------------

#[tauri::command(async)]
pub fn get_game_saves(game: String) -> Result<saves::Saves, String> {
    let (game, paths) = open(&game)?;
    Ok(saves::overview(&paths, game))
}

#[tauri::command(async)]
pub fn game_save_backup(game: String) -> Result<(), String> {
    let (game, paths) = open(&game)?;
    let _busy = Busy::take(game)?;
    saves::backup(&paths, game, saves::Reason::Manual)?
        .map(|_| ())
        .ok_or_else(|| "There is nothing to back up yet.".to_string())
}

#[tauri::command(async)]
pub fn game_save_restore(
    state: State<'_, AppState>,
    game: String,
    id: String,
) -> Result<(), String> {
    let (game, paths) = open(&game)?;
    let _busy = idle(&state, game)?;
    saves::restore(&paths, game, &id)
}

#[tauri::command(async)]
pub fn game_save_backup_delete(game: String, id: String) -> Result<(), String> {
    let (game, paths) = open(&game)?;
    let _busy = Busy::take(game)?;
    saves::delete(&paths, &id)
}

#[derive(Serialize)]
pub struct Settings {
    exists: bool,
    values: std::collections::BTreeMap<String, String>,
    running: bool,
}

#[tauri::command(async)]
pub fn get_game_settings(state: State<'_, AppState>, game: String) -> Result<Settings, String> {
    let (game, paths) = open(&game)?;
    let file = paths.data.join(&game.settings_file);
    let (exists, values) = settings_file::values(&file, &game.settings);
    Ok(Settings {
        exists,
        values,
        running: is_running(&state, game),
    })
}

#[tauri::command(async)]
pub fn game_set_setting(
    state: State<'_, AppState>,
    game: String,
    key: String,
    value: String,
) -> Result<(), String> {
    let (game, paths) = open(&game)?;
    // The game writes the whole file itself, over anything changed meanwhile.
    let _busy = idle(&state, game)?;
    let file = paths.data.join(&game.settings_file);
    settings_file::set(&file, &game.settings, &key, &value)
}

// ---------------------------------------------------------------------------
// Texture packs
// ---------------------------------------------------------------------------

/// One change to packs or mods at a time, so no list is written over.
static FILES: Mutex<()> = Mutex::new(());

fn edit_data(
    id: &str,
) -> Result<(&'static Game, Paths, std::sync::MutexGuard<'static, ()>), String> {
    let (game, paths) = open(id)?;
    Ok((game, paths, FILES.lock().unwrap_or_else(|e| e.into_inner())))
}

#[tauri::command(async)]
pub fn list_game_packs(game: String) -> Result<packs::PackList, String> {
    let (game, paths) = open(&game)?;
    let format = current(&paths, game).and_then(|v| v.info().pack_format);
    Ok(packs::list(&paths.data, &cache(), format))
}

#[tauri::command(async)]
pub fn get_game_pack(
    game: String,
    folder: String,
    subpack: Option<String>,
) -> Result<packs::Detail, String> {
    let (game, paths) = open(&game)?;
    let subpack = subpack.as_deref().filter(|s| !s.is_empty());
    packs::get(&paths.data, &cache(), &folder, subpack, &game.packs)
}

#[tauri::command(async)]
pub fn game_packs_set_active(game: String, active: Vec<packs::Active>) -> Result<(), String> {
    let (_, paths, _lock) = edit_data(&game)?;
    packs::set_active(&paths.data, &active)
}

#[tauri::command(async)]
pub fn game_pack_import(game: String, path: String) -> Result<packs::Pack, String> {
    let (_, paths, _lock) = edit_data(&game)?;
    packs::import(&paths.data, &cache(), Path::new(&path))
}

#[tauri::command(async)]
pub fn game_pack_remove(game: String, folder: String) -> Result<(), String> {
    let (_, paths, _lock) = edit_data(&game)?;
    packs::remove(&paths.data, &cache(), &folder)
}

#[tauri::command(async)]
pub fn game_pack_create(
    app: tauri::AppHandle,
    game: String,
    name: String,
    description: String,
    with_originals: bool,
) -> Result<packs::Pack, String> {
    let (spec, paths, _lock) = edit_data(&game)?;
    // The pictures the interface already carries, so they are in the program once.
    let mut originals = Vec::new();
    for piece in spec.packs.pieces.iter().filter(|_| with_originals) {
        let path = format!("games/{}/ui/{}.png", spec.id, piece.name);
        let asset = app
            .asset_resolver()
            .get(path)
            .ok_or("The pictures of the game are missing from Glacier.")?;
        originals.push((piece.name.clone(), asset.bytes));
    }
    packs::create(&paths.data, &cache(), &name, &description, &originals)
}

#[tauri::command(async)]
pub fn game_pack_save(game: String, folder: String, edit: packs::Edit) -> Result<(), String> {
    let (game, paths, _lock) = edit_data(&game)?;
    packs::save(&paths.data, &folder, &edit, &game.packs)
}

#[tauri::command(async)]
pub fn game_pack_set_piece(
    game: String,
    folder: String,
    piece: String,
    path: Option<String>,
) -> Result<(), String> {
    let (game, paths, _lock) = edit_data(&game)?;
    let source = path.as_deref().map(Path::new);
    packs::set_piece(&paths.data, &folder, &piece, source, &game.packs)
}

#[tauri::command(async)]
pub fn game_pack_export(game: String, folder: String, dest: String) -> Result<(), String> {
    let (_, paths, _lock) = edit_data(&game)?;
    packs::export(&paths.data, &folder, Path::new(&dest))
}

// ---------------------------------------------------------------------------
// Mods
// ---------------------------------------------------------------------------

#[tauri::command(async)]
pub fn list_game_mods(game: String) -> Result<mods::ModList, String> {
    let (game, paths) = open(&game)?;
    let api = current(&paths, game).and_then(|v| v.info().mod_api);
    Ok(mods::list(&paths.data, api))
}

#[tauri::command(async)]
pub fn game_mods_set_order(game: String, order: Vec<mods::Ordered>) -> Result<(), String> {
    let (_, paths, _lock) = edit_data(&game)?;
    mods::set_order(&paths.data, &order)
}

#[tauri::command(async)]
pub fn game_mod_import(game: String, path: String) -> Result<mods::Mod, String> {
    let (_, paths, _lock) = edit_data(&game)?;
    mods::import(&paths.data, Path::new(&path))
}

#[tauri::command(async)]
pub fn game_mod_remove(game: String, file: String) -> Result<(), String> {
    let (_, paths, _lock) = edit_data(&game)?;
    mods::remove(&paths.data, &file)
}
