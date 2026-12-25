//! Thin #[tauri::command] wrappers around `gl_launch`'s Java/Bedrock launch
//! pipelines. Business logic (arg construction, package resolution,
//! activation, injection) lives in `gl_launch`/`gl_java`/`gl_injection`;
//! this module resolves instance config from `AppState` + settings, streams
//! the launched process's output to a second `WebviewWindow`, and maps
//! errors to `String` for the frontend.
//!
//! Also drives Discord Rich Presence transitions (playing/idle) around each
//! launch, best-effort — see `integrations::discord_playing_until_exit`.

use gl_launch::java::{JavaLaunchRequest, ResolvedAuth};
use gl_launch::{bedrock as bedrock_launch, java as gl_java_launch};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::commands::console;
use crate::state::AppState;

/// Phase 4: process-registry events, distinct from the console-window-scoped
/// `CONSOLE_*_EVENT`s above (which are single-slot — one console window, one
/// "current" process). These are keyed per-instance so the Footer badge and
/// LogsPanel live-tail can track *every* currently-running Java instance, not
/// just whichever one most recently opened the console window.
pub const JAVA_LOG_LINE_EVENT: &str = "java-log-line";
pub const JAVA_PROCESS_CHANGED_EVENT: &str = "java-process-changed";

/// Synthetic registry key for `launch_java_version`'s bare-version launches,
/// which have no instance id to key off of.
fn version_registry_key(version_id: &str) -> String {
    format!("version:{version_id}")
}

#[derive(Clone, serde::Serialize)]
struct JavaLogLinePayload<'a> {
    instance_id: &'a str,
    line: String,
    level: &'a str, // "stdout" | "stderr" | "info"
}

#[derive(Clone, serde::Serialize)]
struct JavaProcessChangedPayload<'a> {
    instance_id: &'a str,
    status: &'a str, // "started" | "running" | "exited"
    #[serde(skip_serializing_if = "Option::is_none")]
    exit_code: Option<i32>,
}

/// Registry key of whichever Java process the console window is currently
/// attached to — the console is a single shared window, so "stop" or
/// force-close always targets the one currently shown there. Actual
/// per-instance tracking (list/kill/query by id, for multiple instances
/// running in parallel with no console attached) lives in
/// `state.java_processes` (`gl_launch::ProcessRegistry`) — see
/// `commands::java_process::kill_instance`/`list_running_instances`, which
/// already key correctly by instance id. This slot only needs to remember
/// "which one is on screen right now."
static CONSOLE_JAVA_KEY: Mutex<Option<String>> = Mutex::new(None);

/// Force-kills a process by PID, matching `Process.Kill(entireProcessTree:
/// true)` from the original's `ForceCloseLaunch`. `taskkill /T` recurses to
/// child processes (e.g. a launcher wrapper spawning the real `java.exe`).
fn kill_process_tree(pid: u32) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .status();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status();
    }
}

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

/// Wakes a Java launch that is still downloading or repairing, so Stop ends it
/// before the game starts.
static LAUNCH_CANCELLED: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// Force-aborts the launch or game the console is showing. Safe to call when
/// nothing runs. Only ever touches that one game: stopping a Java instance
/// must not kill a Bedrock world someone else in the house is playing.
#[tauri::command]
pub fn cancel_launch(state: State<'_, AppState>) {
    console::note_stop_requested();
    match console::current_edition().as_str() {
        "java" => {
            LAUNCH_CANCELLED.notify_waiters();
            if let Some(key) = CONSOLE_JAVA_KEY.lock().ok().and_then(|mut g| g.take()) {
                if let Ok(Some(finished)) = state.java_processes.kill(&key) {
                    record_instance_playtime(&state, &key, finished);
                }
            }
        }
        "bedrock" => {
            if let Some(pid) = bedrock_launch::find_game_process() {
                kill_process_tree(pid);
            }
        }
        _ => {}
    }
}

fn emit_status(app: &AppHandle, status: &'static str, pid: Option<u32>, message: Option<String>) {
    console::set_status(app, status, pid, message);
}

fn emit_log(app: &AppHandle, stream: &str, line: String) {
    console::push(app, stream, line);
}

/// Spawns background tasks that pipe a child process's stdout/stderr to the
/// console window line-by-line, and emits `CONSOLE_EXIT_EVENT` once it exits.
/// Never awaited by the caller — launch commands return as soon as the
/// process has started, matching the original's fire-and-forget console
/// attach (`console?.Attach(proc)`).
///
/// `registry` is `Some((registry, registry_key))` for Java launches only
/// (Bedrock doesn't go through this path with a registry key) — when
/// present, every line is *also* pushed into `gl_launch::ProcessRegistry`'s
/// ring buffer and re-emitted as `JAVA_LOG_LINE_EVENT`, and the process is
/// removed from the registry (with `JAVA_PROCESS_CHANGED_EVENT: exited`) once
/// it exits. This taps the existing read loop below; it does not open a
/// second pipe on the child.
fn stream_child_output(
    app: AppHandle,
    mut child: tokio::process::Child,
    registry: Option<(gl_launch::ProcessRegistry, String)>,
) {
    // The console shows one launch at a time. Output is tagged with the
    // session that was current when this process started, so a second
    // instance launched later takes the console over cleanly instead of the
    // two interleaving; this one keeps feeding its own registry log buffer.
    let session = console::current_session();
    let mut readers = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        let app = app.clone();
        let registry = registry.clone();
        readers.push(tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                console::push_for(&app, session, "stdout", line.clone());
                if let Some((reg, key)) = &registry {
                    reg.push_log_line(key, &line);
                    emit_java_log_line(&app, key, line, "stdout");
                }
            }
        }));
    }
    if let Some(stderr) = child.stderr.take() {
        let app = app.clone();
        let registry = registry.clone();
        readers.push(tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                console::push_for(&app, session, "stderr", line.clone());
                if let Some((reg, key)) = &registry {
                    reg.push_log_line(key, &line);
                    emit_java_log_line(&app, key, line, "stderr");
                }
            }
        }));
    }

    tokio::spawn(async move {
        let status = child.wait().await;
        let code = status.ok().and_then(|s| s.code());
        // The last lines are the ones that say why it stopped. A child of the
        // game can keep the pipe open, so don't wait for ever.
        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), async {
            for reader in readers {
                let _ = reader.await;
            }
        })
        .await;
        console::mark_exited(&app, session, code);
        if let Some((reg, key)) = registry {
            // Persist the session before announcing the exit, so a UI refresh
            // triggered by the event below already reads the new totals.
            if let Some(finished) = reg.mark_ended(&key, code) {
                if let Some(state) = app.try_state::<AppState>() {
                    record_instance_playtime(&state, &key, finished);
                    crate::refresh_tray_menu(&app);
                }
            }
            if let Ok(mut guard) = CONSOLE_JAVA_KEY.lock() {
                if guard.as_deref() == Some(key.as_str()) {
                    guard.take();
                }
            }
            let _ = app.emit(
                JAVA_PROCESS_CHANGED_EVENT,
                JavaProcessChangedPayload {
                    instance_id: &key,
                    status: "exited",
                    exit_code: code,
                },
            );
        }
    });
}

/// Adds a finished Java session to its instance's running playtime total and
/// writes the matching entry to stats.json. Keys that aren't a real instance
/// (bare-version launches) simply don't match an instance, so only the stats
/// entry is written for them. Zero-length sessions are skipped.
pub(crate) fn record_instance_playtime(
    state: &AppState,
    key: &str,
    finished: gl_launch::FinishedProcess,
) {
    if finished.played_secs == 0 {
        return;
    }
    let secs = finished.played_secs as i64;
    let label = match state.java_instances.lock() {
        Ok(svc) => {
            let _ = svc.record_session(key, finished.played_secs);
            svc.get(key)
                .map(|inst| inst.name)
                .unwrap_or_else(|| key.to_string())
        }
        Err(_) => key.to_string(),
    };
    let _ = super::logs::record_completed_session(finished.started_at, secs, "java", label);
}

fn emit_java_log_line(app: &AppHandle, instance_id: &str, line: String, level: &str) {
    let _ = app.emit(
        JAVA_LOG_LINE_EVENT,
        JavaLogLinePayload {
            instance_id,
            line,
            level,
        },
    );
}

/// Resolves auth for a Java launch from `LauncherSettings`, mirroring
/// `JavaGameLauncher.ResolveAuthValuesAsync` — now WITH the proactive live
/// MSA token-refresh call NoRiskClient's `minecraft_auth.rs` does before
/// launch (a 12h buffer via `gl_auth::token_needs_refresh`), where earlier
/// this project only used whatever was cached in settings. If the cached
/// token is expired or inside that buffer and a `xbox_live_refresh_token` is
/// on file, attempts `gl_auth::refresh` and persists the refreshed values
/// back to settings on success. A refresh failure never makes things worse
/// than before this change: a still-valid (if soon-to-expire) cached token
/// is still used, and only a *hard*-expired token with no usable refresh
/// falls back to offline mode, exactly like the prior fallback-on-failure
/// path.
async fn resolve_java_auth(
    http: &reqwest::Client,
    settings: &mut gl_settings::LauncherSettings,
) -> ResolvedAuth {
    if settings.java_offline_mode {
        let name = if settings.java_offline_username.trim().is_empty() {
            "Player".to_string()
        } else {
            settings.java_offline_username.trim().to_string()
        };
        return ResolvedAuth::Offline { username: name };
    }

    if !settings.java_access_token.is_empty()
        && !settings.java_uuid.is_empty()
        && !settings.java_username.is_empty()
    {
        let expiry_unix = time_from_rfc3339(&settings.java_access_token_expiry)
            .map(|s| s as i64)
            .unwrap_or(0);
        let now = now_unix();
        let needs_refresh = gl_auth::token_needs_refresh(expiry_unix, now);

        if needs_refresh && !settings.xbox_live_refresh_token.is_empty() {
            match gl_auth::refresh(http, &settings.xbox_live_refresh_token).await {
                Ok(result) => {
                    store_refreshed_tokens(settings, &result);
                    return ResolvedAuth::Msa {
                        username: settings.java_username.clone(),
                        uuid: settings.java_uuid.clone(),
                        access_token: settings.java_access_token.clone(),
                    };
                }
                Err(_) => {
                    // Proactive refresh failed (offline, revoked, transient
                    // error). Fall through to the cached-token check below —
                    // same "swallow and keep going" behavior as before this
                    // change, just reached via a different branch.
                }
            }
        }

        if expiry_unix > now {
            return ResolvedAuth::Msa {
                username: settings.java_username.clone(),
                uuid: settings.java_uuid.clone(),
                access_token: settings.java_access_token.clone(),
            };
        }
    }

    let name = if settings.username.trim().is_empty() {
        "Player".to_string()
    } else {
        settings.username.trim().to_string()
    };
    ResolvedAuth::Offline { username: name }
}

/// Puts freshly refreshed Microsoft tokens into `settings` and saves them.
///
/// A refresh token works once, so the new one has to replace the old one
/// everywhere it is kept: also in the saved-accounts list, or switching to
/// this account later would bring back a dead token. The saved top-level
/// values change only if the player hasn't switched account in the meantime.
/// Best effort: a failed save must not block a launch, the next one refreshes
/// again.
pub(crate) fn store_refreshed_tokens(
    settings: &mut gl_settings::LauncherSettings,
    result: &gl_auth::SignInResult,
) {
    let old_uuid = settings.java_uuid.clone();
    apply_refreshed_tokens(settings, &old_uuid, result);
    let _ = gl_settings::update(|s| apply_refreshed_tokens(s, &old_uuid, result));
}

fn apply_refreshed_tokens(
    s: &mut gl_settings::LauncherSettings,
    account_uuid: &str,
    result: &gl_auth::SignInResult,
) {
    let expiry = unix_to_rfc3339(result.minecraft_access_token_expiry_unix);
    if s.java_uuid == account_uuid {
        s.java_username = result.minecraft_profile.name.clone();
        s.java_uuid = result.minecraft_profile.uuid.clone();
        s.java_access_token = result.minecraft_access_token.clone();
        s.java_access_token_expiry = expiry.clone();
        if let Some(refresh) = &result.live_refresh_token {
            s.xbox_live_refresh_token = refresh.clone();
        }
    }
    for account in &mut s.java_accounts {
        if account.uuid == result.minecraft_profile.uuid {
            account.username = result.minecraft_profile.name.clone();
            account.minecraft_access_token = result.minecraft_access_token.clone();
            account.minecraft_access_token_expiry = expiry.clone();
            if let Some(refresh) = &result.live_refresh_token {
                account.refresh_token = refresh.clone();
            }
        }
    }
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Inverse of [`time_from_rfc3339`]: Unix-seconds → `YYYY-MM-DDTHH:MM:SSZ`,
/// via the standard `civil_from_days` algorithm (Howard Hinnant's), so a
/// refreshed token's expiry round-trips through settings in the same format
/// this launcher already writes (and `time_from_rfc3339` already parses).
pub(crate) fn unix_to_rfc3339(secs: i64) -> String {
    let days = secs.div_euclid(86400);
    let secs_of_day = secs.rem_euclid(86400);
    let (hour, min, sec) = (
        secs_of_day / 3600,
        (secs_of_day / 60) % 60,
        secs_of_day % 60,
    );

    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
}

/// Minimal RFC 3339 UTC (`YYYY-MM-DDTHH:MM:SSZ`) → Unix-seconds parser,
/// sufficient for the `DateTimeOffset`-formatted timestamps this launcher
/// writes to settings itself.
pub(crate) fn time_from_rfc3339(s: &str) -> Result<u64, ()> {
    let s = s.trim();
    if s.len() < 19 {
        return Err(());
    }
    let year: i64 = s.get(0..4).and_then(|v| v.parse().ok()).ok_or(())?;
    let month: i64 = s.get(5..7).and_then(|v| v.parse().ok()).ok_or(())?;
    let day: i64 = s.get(8..10).and_then(|v| v.parse().ok()).ok_or(())?;
    let hour: i64 = s.get(11..13).and_then(|v| v.parse().ok()).ok_or(())?;
    let min: i64 = s.get(14..16).and_then(|v| v.parse().ok()).ok_or(())?;
    let sec: i64 = s.get(17..19).and_then(|v| v.parse().ok()).ok_or(())?;

    // Days-since-epoch via a standard civil-from-days algorithm (Howard
    // Hinnant's `days_from_civil`), avoiding a chrono dependency.
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days_since_epoch = era * 146097 + doe - 719468;

    let secs = days_since_epoch * 86400 + hour * 3600 + min * 60 + sec;
    if secs < 0 {
        Err(())
    } else {
        Ok(secs as u64)
    }
}

// TODO: scheduled/auto-launch (e.g. "launch every day at 6pm") is not
// implemented — no task-scheduling infra exists in this crate/app to hook
// into; `launch_java_instance` below would be the natural entry point for it.

/// Launches a Java Edition instance end to end: resolves the instance's
/// directory + RAM config from `state.java_instances`, resolves auth from
/// settings, runs the full `gl_launch::java::launch` pipeline, and streams
/// the process to the console window. Returns the spawned PID.
#[tauri::command]
// `extra_jvm_args`: extra raw JVM args appended after the built-in ones,
// e.g. the Glacier Client's `-javaagent:<jarPath>`
// (`GlacierClientService.LaunchAsync`).
pub async fn launch_java_instance(
    app: AppHandle,
    state: State<'_, AppState>,
    instance_id: Option<String>,
    extra_jvm_args: Option<Vec<String>>,
    // `host[:port]` to join right away, for this launch only.
    server: Option<String>,
) -> Result<u32, String> {
    let settings = gl_settings::load().map_err(|e| {
        gl_settings::user_error::friendly("Could not launch Java instance", &e.to_string())
    })?;

    let (inst, shared_root, effective_config) = {
        let svc = state.java_instances.lock().map_err(|_| {
            gl_settings::user_error::friendly(
                "Could not launch Java instance",
                "java instance service lock poisoned",
            )
        })?;
        let instances = svc.instances();
        let inst = match &instance_id {
            Some(id) => instances
                .iter()
                .find(|i| i.id.eq_ignore_ascii_case(id))
                .cloned()
                .ok_or_else(|| {
                    gl_settings::user_error::friendly(
                        "Could not launch Java instance",
                        &format!("Java instance not found: {id}"),
                    )
                })?,
            None => instances
                .iter()
                .find(|i| i.id == settings.java_active_instance_id)
                .or_else(|| instances.first())
                .cloned()
                .ok_or_else(|| {
                    gl_settings::user_error::friendly(
                        "Could not launch Java instance",
                        "No Java instance configured.",
                    )
                })?,
        };
        let defaults = gl_java::GlobalJavaDefaults {
            max_ram_mb: settings.java_max_ram_mb,
            min_ram_mb: settings.java_min_ram_mb,
            custom_jvm_args: settings.java_custom_jvm_args.clone(),
            fullscreen: settings.java_fullscreen,
            use_custom_resolution: settings.java_use_custom_resolution,
            window_width: settings.java_window_width,
            window_height: settings.java_window_height,
            server_address: settings.java_server_address.clone(),
            server_port: settings.java_server_port,
            java_runtime_path: settings.java_runtime_path.clone(),
        };
        let mut effective_config = gl_java::effective(&inst, &defaults);
        if let Some(server) = server.filter(|s| !s.trim().is_empty()) {
            effective_config.quick_play = Some(format!("server:{}", server.trim()));
        }
        (inst, svc.root_dir().to_path_buf(), effective_config)
    };

    if state.java_processes.pid_of(&inst.id).is_some() {
        return Err(format!("\"{}\" is already running.", inst.name));
    }

    if super::modpack::is_updating(&state, &inst.id) {
        return Err(format!("\"{}\" is being updated.", inst.name));
    }

    let game_dir = PathBuf::from(&inst.directory);
    let runtime_roots = runtime_roots(&shared_root);
    let registry_key = inst.id.clone();
    let instance_extra_jvm_args = inst.extra_jvm_args.clone();

    let LaunchTarget { version_id, mc_dir } =
        launch_target(&inst, &shared_root, &settings.java_active_version)?;

    // Instance-level JVM-args preset/custom args (feature 3) come before the
    // caller-supplied `extra_jvm_args` (e.g. the Glacier Client's
    // `-javaagent:...`), which must stay last so it can't be shadowed.
    let mut combined_extra_jvm_args = instance_extra_jvm_args;
    combined_extra_jvm_args.extend(extra_jvm_args.unwrap_or_default());

    let result = launch_java_with(
        app,
        state.java_processes.clone(),
        registry_key,
        state.http.clone(),
        settings,
        mc_dir,
        game_dir,
        version_id,
        effective_config,
        runtime_roots,
        combined_extra_jvm_args,
    )
    .await;
    result.map_err(|e| {
        // The Java message already says what to do; don't swap it for a
        // generic network hint.
        if e.starts_with(gl_java::JAVA_UNAVAILABLE_PREFIX) {
            e
        } else {
            gl_settings::user_error::friendly("Could not launch Java instance", &e)
        }
    })
}

/// What an instance launches, and from which Minecraft folder.
pub(crate) struct LaunchTarget {
    pub version_id: String,
    pub mc_dir: PathBuf,
}

pub(crate) fn launch_target(
    inst: &gl_java::JavaInstance,
    shared_root: &std::path::Path,
    default_version: &str,
) -> Result<LaunchTarget, String> {
    // The loader profile the installer produced when one is configured, else
    // the instance's own version, else the global default version (instances
    // made with the quick "New" button carry none).
    let version_id = [
        inst.loader_profile_id.as_deref().unwrap_or_default(),
        &inst.version_id,
        default_version,
    ]
    .into_iter()
    .map(|v| v.trim().to_string())
    .find(|v| !v.is_empty())
    .ok_or_else(|| {
        format!(
            "\"{}\" has no Minecraft version yet. Open the instance and pick one first.",
            inst.name
        )
    })?;

    // Every install command (versions, loaders, libraries, assets) writes
    // into the shared Java root, so that is the `.minecraft` the game is
    // launched against, with the instance folder as its game directory.
    // An imported instance that carries its own complete `versions/` tree
    // (official `.minecraft` / MultiMC imports) keeps launching from itself.
    let own = PathBuf::from(&inst.directory);
    let has_profile = |root: &std::path::Path| {
        root.join("versions")
            .join(&version_id)
            .join(format!("{version_id}.json"))
            .is_file()
    };
    let mc_dir = if !has_profile(shared_root) && has_profile(&own) {
        own
    } else {
        shared_root.to_path_buf()
    };
    Ok(LaunchTarget { version_id, mc_dir })
}

/// Glacier's runtime folders: the shared one every installer downloads into,
/// then the places earlier builds used.
pub(crate) fn runtime_roots(java_root: &std::path::Path) -> Vec<PathBuf> {
    let mut roots = vec![super::runtimes_dir()];
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let fixed = gl_java::RuntimeDownloadService::default_runtimes_root(home.as_ref());
        if fixed != roots[0] {
            roots.push(fixed);
        }
    }
    roots.push(java_root.join("runtimes"));
    roots
}

/// Installs the vanilla version `id` from Mojang's manifest into `mc_dir`.
/// `Ok(false)` when Mojang publishes no such version. Progress is reported on
/// the same `java-install-progress` event the Versions panel's installs use.
async fn install_vanilla_version(
    app: &AppHandle,
    mc_dir: &std::path::Path,
    id: &str,
) -> Result<bool, String> {
    let manifest = {
        let state = app.state::<AppState>();
        let mut guard = state.java_versions.lock().await;
        let versions = guard
            .get_versions(&mc_dir.join("versions"), None)
            .await
            .map_err(|e| e.to_string())?;
        versions
    };
    let Some(version) = manifest.into_iter().find(|v| v.id == id) else {
        return Ok(false);
    };

    emit_status(app, "starting", None, None);
    emit_log(app, "info", format!("Installing Minecraft {id}..."));
    gl_java::InstallService::new()
        .install(&version, mc_dir, |progress| {
            let _ = app.emit(
                "java-install-progress",
                serde_json::json!({
                    "version_id": id,
                    "stage": progress.stage,
                    "percent": progress.percent,
                }),
            );
        })
        .await
        .map_err(|e| format!("Couldn't install Minecraft {id}: {e}"))?;
    Ok(true)
}

/// Makes sure `version_id` (and every vanilla version it inherits from) is
/// actually installed under `mc_dir` before a launch, downloading whatever
/// is missing — so "create instance → Play" works without a detour through
/// the Versions panel, and an interrupted install repairs itself. Loader
/// profiles themselves are never fetched here (their installers own that),
/// only their libraries.
pub(crate) async fn ensure_java_version_ready(
    app: &AppHandle,
    mc_dir: &std::path::Path,
    version_id: &str,
) -> Result<(), String> {
    // A loader profile inherits from one vanilla version; a few rounds cover
    // "profile present, parent missing" plus "nothing present at all".
    for _ in 0..3 {
        let Some(missing) = gl_java::launcher::broken_version_in_chain(version_id, mc_dir) else {
            break;
        };
        if !install_vanilla_version(app, mc_dir, &missing).await? {
            return Err(if missing == version_id {
                format!("Minecraft {missing} isn't installed and isn't a version Mojang publishes. Reinstall it (or its mod loader) from the instance's settings.")
            } else {
                format!("{version_id} needs Minecraft {missing}, which isn't installed and couldn't be found in Mojang's version list.")
            });
        }
    }

    let Some((vanilla, files, assets)) = scan_install(mc_dir, version_id).await else {
        // The launch pipeline reports what's wrong with it.
        return Ok(());
    };
    if files == 0 && assets == 0 {
        return Ok(());
    }
    emit_log(
        app,
        "info",
        "Some game files are missing. Repairing them...".to_string(),
    );
    // Failures are only logged: missing libraries are reported by the launch
    // itself, and a game with missing assets (offline) still starts.
    if scan_install(mc_dir, &vanilla)
        .await
        .is_some_and(|(_, files, assets)| files > 0 || assets > 0)
    {
        if let Err(e) = install_vanilla_version(app, mc_dir, &vanilla).await {
            emit_log(app, "warn", e);
        }
    }
    if let Err(e) = gl_java::InstallService::new()
        .repair_libraries(version_id, mc_dir)
        .await
    {
        emit_log(app, "warn", format!("Couldn't download every library: {e}"));
    }
    Ok(())
}

/// `(vanilla version id, missing jar/library files, missing assets)`, or
/// `None` when the version profile can't be read.
async fn scan_install(mc_dir: &std::path::Path, id: &str) -> Option<(String, usize, usize)> {
    let (mc_dir, id) = (mc_dir.to_path_buf(), id.to_string());
    tauri::async_runtime::spawn_blocking(move || {
        let profile = gl_java::launcher::read_version_profile(&id, &mc_dir).ok()?;
        let files = gl_java::launcher::missing_files(&profile, &mc_dir).len();
        let assets = gl_java::launcher::missing_assets(&profile);
        Some((profile.jar_version_id, files, assets))
    })
    .await
    .ok()
    .flatten()
}

/// Pre-launch, non-blocking health check (feature 1): Java-version match for
/// the instance's pinned version, configured heap vs currently available
/// RAM, and free disk space on the instance's drive. Returns warnings only —
/// never an error that would block Launch — mirroring
/// `gl_java::prelaunch::check`'s own contract. `id: None` checks whatever
/// instance `launch_java_instance` would resolve to (active instance).
#[tauri::command(async)]
pub fn java_prelaunch_check(
    state: State<'_, AppState>,
    id: Option<String>,
) -> Result<Vec<gl_java::PrelaunchWarning>, String> {
    let settings = gl_settings::load().map_err(|e| e.to_string())?;

    let (instance, mc_dir, runtimes_roots) = {
        let svc = state
            .java_instances
            .lock()
            .map_err(|_| "java instance service lock poisoned".to_string())?;
        let instances = svc.instances();
        let inst = match &id {
            Some(id) => instances
                .iter()
                .find(|i| i.id.eq_ignore_ascii_case(id))
                .cloned()
                .ok_or_else(|| format!("Java instance not found: {id}"))?,
            None => instances
                .iter()
                .find(|i| i.id == settings.java_active_instance_id)
                .or_else(|| instances.first())
                .cloned()
                .ok_or_else(|| "No Java instance configured.".to_string())?,
        };
        // Versions live in the shared Java root (see `launch_java_instance`),
        // which sits on the same drive as the instance folders.
        let mc_dir = svc.root_dir().to_path_buf();
        let runtimes_roots = runtime_roots(&mc_dir);
        (inst, mc_dir, runtimes_roots)
    };

    let configured_max_ram_mb = if instance.max_ram_mb > 0 {
        instance.max_ram_mb
    } else {
        settings.java_max_ram_mb
    };

    Ok(gl_java::prelaunch::check(
        &instance,
        &mc_dir,
        &settings.java_runtime_path,
        &runtimes_roots,
        configured_max_ram_mb,
        ram_mb().map(|(_, available)| available),
        free_disk_bytes(&mc_dir),
    ))
}

/// Windows-only raw `kernel32`
/// call, matching the exact pattern already used in
/// `commands::utilities::win::memory` / `commands::versions::available_free_space`
/// (no new `sysinfo`/`windows` crate dependency for one call).
#[cfg(windows)]
/// Physical memory as `(total, available)` in MB, best-effort.
pub(crate) fn ram_mb() -> Option<(u64, u64)> {
    #[repr(C)]
    #[allow(non_snake_case, clippy::upper_case_acronyms)]
    struct MEMORYSTATUSEX {
        dwLength: u32,
        dwMemoryLoad: u32,
        ullTotalPhys: u64,
        ullAvailPhys: u64,
        ullTotalPageFile: u64,
        ullAvailPageFile: u64,
        ullTotalVirtual: u64,
        ullAvailVirtual: u64,
        ullAvailExtendedVirtual: u64,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(buffer: *mut MEMORYSTATUSEX) -> i32;
    }
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        dwMemoryLoad: 0,
        ullTotalPhys: 0,
        ullAvailPhys: 0,
        ullTotalPageFile: 0,
        ullAvailPageFile: 0,
        ullTotalVirtual: 0,
        ullAvailVirtual: 0,
        ullAvailExtendedVirtual: 0,
    };
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    if ok == 0 {
        return None;
    }
    Some((
        status.ullTotalPhys / 1_048_576,
        status.ullAvailPhys / 1_048_576,
    ))
}

#[cfg(not(windows))]
pub(crate) fn ram_mb() -> Option<(u64, u64)> {
    None
}

/// Free disk space (bytes) on `path`'s drive, best-effort. Same raw
/// `GetDiskFreeSpaceExW` pattern as `commands::versions::available_free_space`.
#[cfg(windows)]
fn free_disk_bytes(path: &std::path::Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            dir_name: *const u16,
            free_bytes_avail: *mut u64,
            total_bytes: *mut u64,
            total_free_bytes: *mut u64,
        ) -> i32;
    }
    let absolute = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let wide: Vec<u16> = absolute
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free = 0u64;
    let mut total = 0u64;
    let mut total_free = 0u64;
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, &mut total_free) };
    if ok != 0 {
        Some(free)
    } else {
        None
    }
}

#[cfg(not(windows))]
fn free_disk_bytes(_path: &std::path::Path) -> Option<u64> {
    None
}

/// Launches a bare Java version id directly against the shared versions
/// pool (`<java root>/versions`, the same directory `install_java_version`
/// installs into and `list_java_versions` scans), with no instance's
/// mods/saves/config attached. Mirrors `JavaLauncherService.LaunchAsync(v.Id)`
/// — the original's version-scoped launch path, distinct from the
/// instance-scoped `launch_java_instance` this app otherwise uses
/// everywhere (see the Glacier Client launch command for the same
/// adaptation). Used by the flat Versions panel's "Launch" action, which
/// has no instance selector.
#[tauri::command]
pub async fn launch_java_version(
    app: AppHandle,
    state: State<'_, AppState>,
    version_id: String,
) -> Result<u32, String> {
    let settings = gl_settings::load().map_err(|e| e.to_string())?;

    let (mc_dir, runtime_roots) = {
        let svc = state
            .java_instances
            .lock()
            .map_err(|_| "java instance service lock poisoned".to_string())?;
        (svc.root_dir().to_path_buf(), runtime_roots(svc.root_dir()))
    };

    // No instance is involved for a bare version launch, so the "effective"
    // config is just the global defaults with nothing overridden.
    let defaults = gl_java::GlobalJavaDefaults {
        max_ram_mb: settings.java_max_ram_mb,
        min_ram_mb: settings.java_min_ram_mb,
        custom_jvm_args: settings.java_custom_jvm_args.clone(),
        fullscreen: settings.java_fullscreen,
        use_custom_resolution: settings.java_use_custom_resolution,
        window_width: settings.java_window_width,
        window_height: settings.java_window_height,
        server_address: settings.java_server_address.clone(),
        server_port: settings.java_server_port,
        java_runtime_path: settings.java_runtime_path.clone(),
    };
    let effective_config = gl_java::effective(&gl_java::JavaInstance::default(), &defaults);
    let registry_key = version_registry_key(&version_id);

    launch_java_with(
        app,
        state.java_processes.clone(),
        registry_key,
        state.http.clone(),
        settings,
        mc_dir.clone(),
        mc_dir,
        version_id,
        effective_config,
        runtime_roots,
        Vec::new(),
    )
    .await
}

/// Shared tail of both Java launch commands, once `mc_dir`/`version_id` are
/// resolved: builds the launch request, opens the console window, runs
/// `gl_launch::java::launch`, and wires up Discord presence / suspend-guard
/// / output streaming exactly the same way for either entry point.
#[allow(clippy::too_many_arguments)]
async fn launch_java_with(
    app: AppHandle,
    processes: gl_launch::ProcessRegistry,
    registry_key: String,
    http: reqwest::Client,
    mut settings: gl_settings::LauncherSettings,
    mc_dir: PathBuf,
    game_dir: PathBuf,
    version_id: String,
    effective_config: gl_java::EffectiveLaunchConfig,
    runtime_roots: Vec<PathBuf>,
    extra_jvm_args: Vec<String>,
) -> Result<u32, String> {
    let bundled_runtime_root = mc_dir.join("runtime");
    let explicit_java_path = effective_config.java_path.clone().map(PathBuf::from);
    let extra_game_args = effective_config.extra_game_args.clone();
    let auth = resolve_java_auth(&http, &mut settings).await;
    let discord_place =
        effective_config
            .quick_play
            .as_deref()
            .map(|target| match target.split_once(':') {
                Some(("server" | "world", name)) => name.to_string(),
                Some(("realm", _)) => "Realms".to_string(),
                _ => target.to_string(),
            });
    let options = effective_config.into_launch_options(extra_jvm_args, settings.xbox_xuid.clone());

    let discord_version_tag = version_id.clone();
    let console_title = format!("Minecraft Java \u{b7} {version_id}");
    let req = JavaLaunchRequest {
        version_id,
        mc_dir,
        game_dir,
        explicit_java_path,
        bundled_runtime_root,
        runtime_roots,
        options,
        auth,
        extra_game_args,
    };

    // The console is about to show this launch. Until its game runs, Stop must
    // not reach another instance that was started earlier.
    if let Ok(mut key) = CONSOLE_JAVA_KEY.lock() {
        *key = None;
    }
    console::begin(
        &app,
        &console_title,
        "java",
        Some(req.game_dir.join("logs").to_string_lossy().into_owned()),
    );
    if settings.show_launch_console {
        console::open_window(&app)?;
    }
    emit_log(
        &app,
        "info",
        format!(
            ".minecraft = {} | game dir = {}",
            req.mc_dir.display(),
            req.game_dir.display()
        ),
    );

    let prepare_and_start = async {
        ensure_java_version_ready(&app, &req.mc_dir, &req.version_id).await?;

        // Mods first, so the game starts with the versions that were just
        // installed. Instances only: a bare version launch has no mods folder.
        if !registry_key.starts_with("version:") {
            if let Some(n) =
                crate::commands::auto_update::update_instance_mods(&app, &registry_key).await
            {
                emit_log(&app, "info", format!("Updated {n} mod(s)."));
            }
        }
        gl_java_launch::launch(req, |stream: &str, line: String| {
            emit_log(&app, stream, line)
        })
        .await
        .map_err(|e| e.to_string())
    };
    // Dropping the future stops whatever it was downloading. Starting the game
    // is its last step, so a started game is never lost this way.
    let launched = tokio::select! {
        result = prepare_and_start => result,
        () = LAUNCH_CANCELLED.notified() => Err("Launch stopped.".to_string()),
    };
    let launched = match launched {
        Ok(l) => l,
        Err(msg) => {
            emit_status(&app, "failed", None, Some(msg.clone()));
            return Err(msg);
        }
    };

    emit_log(&app, "info", format!("Started PID {}", launched.pid));
    emit_log(&app, "info", launched.command_line.clone());

    let pid = launched.pid;
    if let Ok(mut guard) = CONSOLE_JAVA_KEY.lock() {
        *guard = Some(registry_key.clone());
    }
    super::integrations::discord_playing_until_exit(
        &app,
        &registry_key,
        pid,
        gl_integrations::discord::Game {
            edition: gl_integrations::discord::Edition::Java,
            detail: gl_integrations::discord::java_version_label(&discord_version_tag),
            place: discord_place,
        },
        None,
    );
    emit_status(&app, "running", Some(pid), None);
    if settings.prevent_game_suspend {
        spawn_suspend_guard(pid);
    }
    spawn_background_priority_guard(pid);

    processes.register(&registry_key, pid);
    let _ = app.emit(
        JAVA_PROCESS_CHANGED_EVENT,
        JavaProcessChangedPayload {
            instance_id: &registry_key,
            status: "started",
            exit_code: None,
        },
    );
    stream_child_output(app, launched.child, Some((processes, registry_key)));

    Ok(pid)
}

/// `PreventGameSuspend`: holds `ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED` for
/// as long as `pid` is alive, then releases it. Runs on a blocking thread —
/// the wait is a plain `WaitForSingleObject`, not awaitable.
fn spawn_suspend_guard(pid: u32) {
    tauri::async_runtime::spawn_blocking(move || {
        gl_injection::set_prevent_suspend(true);
        gl_injection::wait_for_process_exit(pid);
        gl_injection::set_prevent_suspend(false);
    });
}

/// While a game runs, drop the launcher's own priority so the game gets CPU
/// first, then restore it when the game exits. Mirrors `spawn_suspend_guard`:
/// the wait happens on a blocking thread, never the async executor.
fn spawn_background_priority_guard(pid: u32) {
    tauri::async_runtime::spawn_blocking(move || {
        gl_injection::set_launcher_background_priority(true);
        gl_injection::wait_for_process_exit(pid);
        gl_injection::set_launcher_background_priority(false);
    });
}

/// Launches Bedrock connected directly to a server via the
/// `minecraft://?addExternalServer=` deep link. Mirrors `LaunchServerAsync`:
/// runs the normal launch first (so the client DLL, if any, is already
/// injected), then fires the deep link as a follow-up. Best-effort — a
/// deep-link failure doesn't fail the launch itself, matching the original's
/// swallow-and-continue behaviour.
#[tauri::command]
pub async fn launch_bedrock_server(
    app: AppHandle,
    dll_path: Option<String>,
    server_name: String,
    host: String,
    port: u16,
) -> Result<u32, String> {
    let place = if server_name.trim().is_empty() {
        host.clone()
    } else {
        server_name.clone()
    };
    let pid = launch_bedrock(app.clone(), dll_path, Some(place)).await?;

    if let Err(e) = bedrock_launch::connect_external_server(&server_name, &host, port).await {
        emit_log(
            &app,
            "warn",
            format!("Launch & connect: deep link failed: {e}"),
        );
    }

    Ok(pid)
}

/// Launches Bedrock (vanilla, or with an optional client DLL injected after
/// `Settings.InjectionDelayMs`). Returns the game process PID.
#[tauri::command]
pub async fn launch_bedrock_instance(
    app: AppHandle,
    dll_path: Option<String>,
) -> Result<u32, String> {
    launch_bedrock(app, dll_path, None).await
}

/// `place` is the server it joins, for Discord.
async fn launch_bedrock(
    app: AppHandle,
    dll_path: Option<String>,
    place: Option<String>,
) -> Result<u32, String> {
    let settings = gl_settings::load().map_err(|e| {
        gl_settings::user_error::friendly("Could not launch Bedrock", &e.to_string())
    })?;

    let client_label = dll_path
        .as_deref()
        .map(|p| {
            std::path::Path::new(p)
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.to_string())
        })
        .unwrap_or_else(|| "Vanilla".to_string());
    let session = console::begin(
        &app,
        &format!("Minecraft Bedrock \u{b7} {client_label}"),
        "bedrock",
        console::bedrock_content_log_dir().map(|d| d.to_string_lossy().into_owned()),
    );
    if settings.show_launch_console {
        console::open_window(&app)?;
    }

    // Feature 20: auto-backup-every-N-launches, checked right before launch.
    // Best-effort — a failed backup must never block the game from starting.
    match crate::commands::bedrock::maybe_run_bedrock_auto_backup() {
        Ok(Some(path)) => emit_log(&app, "info", format!("Auto-backup created: {path}")),
        Ok(None) => {}
        Err(e) => emit_log(&app, "warn", format!("Auto-backup skipped: {e}")),
    }
    emit_log(
        &app,
        "info",
        match dll_path.as_deref() {
            Some(p) => format!("Launching Minecraft Bedrock with {p}"),
            None => "Launching Minecraft Bedrock (vanilla, no client)".to_string(),
        },
    );

    // `AccelerateLoadingMs`: stop RuntimeBroker after this delay to shorten
    // Bedrock's UWP loading-screen throttle. Fire-and-forget — best-effort,
    // never blocks or fails the launch.
    if settings.accelerate_loading_ms > 0 {
        let delay = settings.accelerate_loading_ms.max(0) as u64;
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
            gl_injection::kill_processes_by_name("RuntimeBroker.exe");
        });
    }

    let result = match bedrock_launch::launch(
        dll_path.as_ref().map(PathBuf::from),
        // Clamp the user's minimum wait to 0.5..=30 seconds (the sliders
        // start at 0.5); 0 keeps its
        // existing meaning (no extra minimum, window-readiness fallback).
        match settings.injection_delay_ms.max(0) as u64 {
            0 => 0,
            ms => ms.clamp(500, 30_000),
        },
        settings.verify_injection,
    )
    .await
    {
        Ok(r) => r,
        Err(e) => {
            let msg = gl_settings::user_error::friendly("Could not launch Bedrock", &e.to_string());
            emit_status(&app, "failed", None, Some(msg.clone()));
            return Err(msg);
        }
    };

    emit_log(
        &app,
        "info",
        format!(
            "Bedrock package: {}!{}{}",
            result.package.family_name,
            result.package.application_id,
            if result.package.is_preview {
                " (Preview)"
            } else {
                ""
            }
        ),
    );
    emit_log(
        &app,
        "info",
        if result.was_already_running {
            format!("Minecraft already running (PID {}). Reusing.", result.pid)
        } else {
            format!("Minecraft started (PID {}).", result.pid)
        },
    );
    emit_status(&app, "running", Some(result.pid), None);
    if settings.prevent_game_suspend {
        spawn_suspend_guard(result.pid);
    }

    let client = gl_integrations::discord::bedrock_client_name(dll_path.as_deref());
    let version =
        bedrock_launch::short_version(&bedrock_launch::installed_version().display_version)
            .unwrap_or_default();
    super::integrations::discord_playing_until_exit(
        &app,
        "bedrock",
        result.pid,
        gl_integrations::discord::Game {
            edition: gl_integrations::discord::Edition::Bedrock,
            detail: [version.as_str(), client]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
            place,
        },
        Some(client.to_string()),
    );
    if let Some(dll) = dll_path.as_deref() {
        emit_log(
            &app,
            "info",
            format!(
                "Client injected{}: {dll}",
                if settings.verify_injection {
                    " and verified"
                } else {
                    ""
                }
            ),
        );
    }
    console::spawn_bedrock_tail(app.clone(), session, result.pid);
    spawn_console_exit_on_pid(app.clone(), session, result.pid);

    Ok(result.pid)
}

/// Bedrock has no `tokio::process::Child` to `.wait()` on: it is a packaged
/// app tracked only by PID. Waits for that PID to exit and closes out the
/// console session, so the window shows "Exited" (and auto-close works) for
/// Bedrock exactly as it does for Java.
fn spawn_console_exit_on_pid(app: AppHandle, session: u64, pid: u32) {
    tauri::async_runtime::spawn_blocking(move || {
        gl_injection::wait_for_process_exit(pid);
        console::mark_exited(&app, session, None);
    });
}

#[tauri::command(async)]
pub fn is_bedrock_game_running() -> bool {
    bedrock_launch::find_game_process().is_some()
}

/// Java's `tokio::process::Child` isn't shared out to the frontend, so this
/// checks `state.java_processes` (every instance the process registry
/// currently tracks as running) rather than name-matching
/// `java.exe`/`javaw.exe` — that would false-positive on any other running
/// Java application. Reflects *all* running Java instances, not just
/// whichever one the console window last attached to. Bedrock's
/// `is_bedrock_game_running` gets away with name-matching because it's
/// UWP-scoped by package family.
#[tauri::command(async)]
pub fn is_java_game_running(state: State<'_, AppState>) -> bool {
    java_games_run(&state)
}

/// Whether a Java game runs. The registry also holds our own games (`game:`).
pub(super) fn java_games_run(state: &AppState) -> bool {
    let running = state.java_processes.list();
    running.iter().any(|p| !p.instance_id.starts_with("game:"))
}

/// Port of `GameConsoleWindow.SaveBtn_Click`: writes the console's full text
/// to a path the user already chose via a save dialog.
#[tauri::command(async)]
pub fn save_console_log(path: String, content: String) -> Result<(), String> {
    std::fs::write(path, content).map_err(|e| e.to_string())
}

/// Port of `GameConsoleWindow.ShareBtn_Click`: uploads the console's full
/// text to mclo.gs and returns the share URL.
#[tauri::command]
pub async fn upload_console_log_to_mclogs(content: String) -> Result<String, String> {
    let client = reqwest::Client::new();
    let resp = client
        .post("https://api.mclo.gs/1/log")
        .form(&[("content", content.as_str())])
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let status = resp.status();
    let body = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("mclo.gs upload failed (HTTP {status}): {body}"));
    }

    let parsed: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    parsed["url"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "mclo.gs response had no url".to_string())
}

/// Port of `GameConsoleWindow.StopBtn_Click`: kills the process the console
/// window is currently attached to. An alias of [`cancel_launch`] under the
/// console's own name — same underlying kill, different caller.
#[tauri::command(async)]
pub fn console_stop_game(state: State<'_, AppState>) {
    cancel_launch(state);
}

#[cfg(test)]
mod token_refresh_tests {
    use super::*;

    #[test]
    fn unix_to_rfc3339_round_trips_through_time_from_rfc3339() {
        // A handful of real timestamps spanning a leap day and a century
        // boundary, since the civil-date algorithms are easy to get subtly
        // wrong at those edges.
        let samples: &[i64] = &[
            0,             // 1970-01-01T00:00:00Z
            1_700_000_000, // 2023-11-14T22:13:20Z
            951_782_400,   // 2000-02-29T00:00:00Z (leap day)
            1_893_456_000, // 2030-01-01T00:00:00Z
        ];
        for &secs in samples {
            let formatted = unix_to_rfc3339(secs);
            let parsed = time_from_rfc3339(&formatted).expect("must parse what we just formatted");
            assert_eq!(parsed as i64, secs, "round-trip failed for {formatted}");
        }
    }

    #[test]
    fn unix_to_rfc3339_matches_expected_format() {
        assert_eq!(unix_to_rfc3339(0), "1970-01-01T00:00:00Z");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gl_settings::{JavaAccount, LauncherSettings};

    fn refreshed(uuid: &str) -> gl_auth::SignInResult {
        serde_json::from_value(serde_json::json!({
            "xbox_profile": {
                "gamertag": "", "xuid": "", "gamer_picture_url": "",
                "gamerscore": "", "account_tier": "", "bio": ""
            },
            "minecraft_profile": { "uuid": uuid, "name": "A", "skin_url": "" },
            "minecraft_access_token": "new-access",
            "minecraft_access_token_expiry_unix": 1_800_000_000,
            "live_refresh_token": "new-refresh"
        }))
        .unwrap()
    }

    fn settings(active: &str) -> LauncherSettings {
        LauncherSettings {
            java_uuid: active.into(),
            java_access_token: format!("{active}-access"),
            xbox_live_refresh_token: format!("{active}-refresh"),
            java_accounts: ["a", "b"]
                .map(|id| JavaAccount {
                    id: id.into(),
                    uuid: id.into(),
                    refresh_token: format!("{id}-refresh"),
                    ..Default::default()
                })
                .to_vec(),
            ..Default::default()
        }
    }

    #[test]
    fn a_refresh_also_renews_the_saved_account() {
        let mut s = settings("a");
        apply_refreshed_tokens(&mut s, "a", &refreshed("a"));
        assert_eq!(s.java_access_token, "new-access");
        assert_eq!(s.xbox_live_refresh_token, "new-refresh");
        assert_eq!(s.java_accounts[0].refresh_token, "new-refresh");
        assert_eq!(s.java_accounts[1].refresh_token, "b-refresh");
    }

    #[test]
    fn a_refresh_that_ends_after_an_account_switch_leaves_the_new_account_active() {
        let mut s = settings("b");
        apply_refreshed_tokens(&mut s, "a", &refreshed("a"));
        assert_eq!(s.java_uuid, "b");
        assert_eq!(s.java_access_token, "b-access");
        assert_eq!(s.xbox_live_refresh_token, "b-refresh");
        assert_eq!(s.java_accounts[0].refresh_token, "new-refresh");
    }
}
