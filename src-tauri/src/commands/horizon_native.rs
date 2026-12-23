//! Native mods: Horizon compiles `.hnmod` bundles into the game itself. The
//! Horizon launcher owns that build (its own Rust toolchain, Cargo cache and
//! horizon-mixins pipeline, docs/native-mods.md), and exposes it headless as
//! `horizon-launcher native-build`. Glacier runs that command hidden, with the
//! player's go-ahead, so native mods build without opening the Horizon
//! launcher. When that launcher isn't on this PC, Glacier downloads its
//! published Windows zip once (checked against the release's SHA256SUMS).

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use gl_clients::horizon as hz;
use gl_clients::horizon_content::{self as hc, ContentKind};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

#[cfg(windows)]
use std::os::windows::process::CommandExt as _;

use super::launchers::{
    begin_horizon_op, fetch_releases_cached, horizon_game_dir, horizon_layout, official_choice_file,
};
use crate::state::AppState;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const LAUNCHER_EXE: &str = "horizon-launcher.exe";
const LAUNCHER_ZIP: &str = "horizon-launcher-windows-x64.zip";
const PROGRESS_EVENT: &str = "horizon-native-progress";
const TAIL: usize = 40;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct NativeStatus {
    /// The version the Horizon instance plays.
    plays: Option<String>,
    /// For a `native-*` build: the release it was built on.
    base: Option<String>,
    /// Mod ids compiled into the build it plays.
    built_mods: Vec<String>,
    /// Native mod ids installed in the game folder.
    installed_mods: Vec<String>,
    /// `none` (no native mods), `not-built`, `needs-rebuild` or `up-to-date`.
    state: &'static str,
    /// Whether the build tool is already here (no download needed).
    tool_ready: bool,
}

#[derive(Serialize, Clone)]
struct ProgressLine {
    line: String,
}

fn appdata() -> Result<PathBuf, String> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "APPDATA isn't set.".to_string())
}

/// Where Glacier keeps its copy of the Horizon launcher's build tool.
fn tool_dir(state: &AppState) -> PathBuf {
    horizon_layout(state).root.join("launcher-tool")
}

/// The first `horizon-launcher.exe` under `dir`, at most three folders deep.
fn find_exe(dir: &Path, depth: usize) -> Option<PathBuf> {
    let direct = dir.join(LAUNCHER_EXE);
    if direct.is_file() {
        return Some(direct);
    }
    if depth == 0 {
        return None;
    }
    let mut children: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    children.sort();
    children.into_iter().find_map(|c| find_exe(&c, depth - 1))
}

/// True when `exe --version` says it is the Horizon launcher, so a program
/// that only happens to be named Horizon.exe is never driven.
fn is_horizon_launcher(exe: &Path) -> bool {
    let mut cmd = Command::new(exe);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.output()
        .map(|o| {
            o.status.success()
                && String::from_utf8_lossy(&o.stdout)
                    .trim_start()
                    .starts_with("horizon-launcher")
        })
        .unwrap_or(false)
}

/// The Horizon launcher program: an installed or portable one first (checked
/// with `--version`), then Glacier's own copy.
fn find_tool(state: &AppState) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(l) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        for d in [
            l.join("Programs").join("horizon-launcher"),
            l.join("Programs").join("Horizon Launcher"),
            l.join("Programs").join("Horizon"),
            l.join("horizon-launcher"),
        ] {
            candidates.extend(find_exe(&d, 1));
            candidates.push(d.join("Horizon.exe"));
        }
    }
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        for folder in ["Desktop", "Downloads"] {
            candidates.push(home.join(folder).join("Horizon.exe"));
            candidates.push(home.join(folder).join(LAUNCHER_EXE));
        }
    }
    candidates
        .into_iter()
        .filter(|p| p.is_file())
        .find(|p| is_horizon_launcher(p))
        .or_else(|| find_exe(&tool_dir(state), 3))
}

/// Downloads the newest published Horizon launcher zip, checks it against the
/// release's SHA256SUMS and unpacks it into Glacier's tool folder.
async fn download_tool(app: &AppHandle, state: &AppState) -> Result<PathBuf, String> {
    emit(app, "Getting Horizon's build tool (once)");
    let releases = fetch_releases_cached(&state.http).await?;
    let release = releases
        .iter()
        .find(|r| {
            r.tag_name.starts_with("launcher@") && r.assets.iter().any(|a| a.name == LAUNCHER_ZIP)
        })
        .ok_or("Horizon has no published launcher for Windows.")?;
    let sums_url = hz::pick_sums_asset(release)
        .map_err(|e| e.to_string())?
        .browser_download_url
        .clone();
    let sums_text = state
        .http
        .get(&sums_url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Could not download the launcher's checksums: {e}"))?
        .text()
        .await
        .map_err(|e| e.to_string())?;
    let sha256 = hz::expected_sha256(&hz::parse_sha256sums(&sums_text), LAUNCHER_ZIP)
        .map_err(|e| e.to_string())?;
    let zip_url = release
        .assets
        .iter()
        .find(|a| a.name == LAUNCHER_ZIP)
        .map(|a| a.browser_download_url.clone())
        .ok_or("The launcher zip went missing from the release.")?;

    let dir = tool_dir(state);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let zip_path = dir.join(LAUNCHER_ZIP);
    state
        .downloads
        .submit(
            gl_download::DownloadRequest::new(&zip_url, &zip_path)
                .with_sha256(sha256)
                .with_label("Horizon build tool"),
        )
        .join()
        .await
        .map_err(|e| format!("Could not download Horizon's build tool: {e}"))?;

    let target = dir.join(release.tag_name.replace('@', "-"));
    let zip = zip_path.clone();
    let out = target.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        if out.exists() {
            std::fs::remove_dir_all(&out).map_err(|e| e.to_string())?;
        }
        let file = std::fs::File::open(&zip).map_err(|e| e.to_string())?;
        zip::ZipArchive::new(file)
            .and_then(|mut a| a.extract(&out))
            .map_err(|e| format!("Could not unpack Horizon's build tool: {e}"))
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = std::fs::remove_file(&zip_path);
    find_exe(&target, 3).ok_or_else(|| format!("The launcher zip has no {LAUNCHER_EXE}."))
}

fn emit(app: &AppHandle, line: impl Into<String>) {
    let _ = app.emit(PROGRESS_EVENT, ProgressLine { line: line.into() });
}

fn status_of(state: &AppState) -> NativeStatus {
    let installed_mods: Vec<String> =
        hc::list_entries(&horizon_game_dir(state), ContentKind::NativeMod)
            .unwrap_or_default()
            .into_iter()
            .map(|e| if e.id.is_empty() { e.file_name } else { e.id })
            .collect();
    let plays = appdata()
        .ok()
        .and_then(|a| hz::official_instance_version(&a));
    let build_dir = plays.as_ref().and_then(|v| {
        appdata()
            .ok()
            .map(|a| a.join("horizon-launcher").join("versions").join(v))
    });
    let built_mods = build_dir
        .as_deref()
        .and_then(hz::native_build_mods)
        .unwrap_or_default();
    let base = build_dir.as_deref().and_then(hz::native_build_base);
    let is_native = plays.as_deref().is_some_and(|v| v.starts_with("native-"));
    let state_label = if installed_mods.is_empty() && !is_native {
        "none"
    } else if !is_native {
        "not-built"
    } else {
        let mut a = built_mods.clone();
        let mut b = installed_mods.clone();
        a.sort();
        b.sort();
        if a == b {
            "up-to-date"
        } else {
            "needs-rebuild"
        }
    };
    NativeStatus {
        plays,
        base,
        built_mods,
        installed_mods,
        state: state_label,
        tool_ready: find_tool(state).is_some(),
    }
}

#[tauri::command]
pub async fn horizon_native_status(state: State<'_, AppState>) -> Result<NativeStatus, String> {
    Ok(status_of(&state))
}

/// Builds the installed native mods into the game with `horizon-launcher
/// native-build --trust-native-code` (the player confirmed in Glacier).
/// `update` moves to the newest installed Horizon first (a full rebuild).
#[tauri::command]
pub async fn horizon_native_build(
    app: AppHandle,
    state: State<'_, AppState>,
    update: bool,
    allow_version_mismatch: bool,
) -> Result<NativeStatus, String> {
    let _busy = begin_horizon_op()?;
    if state.java_processes.pid_of(hz::PROCESS_KEY).is_some() {
        return Err("Close Horizon before building its native mods.".into());
    }
    let exe = match find_tool(&state) {
        Some(exe) => exe,
        None => download_tool(&app, &state).await?,
    };
    emit(
        &app,
        "Building native mods (the first build can take 20 to 30 minutes)",
    );

    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let mut cmd = Command::new(&exe);
        cmd.arg("native-build")
            .arg("--instance")
            .arg("horizon")
            .arg("--trust-native-code");
        if update {
            cmd.arg("--update");
        }
        if allow_version_mismatch {
            cmd.arg("--allow-version-mismatch");
        }
        if let Some(dir) = exe.parent() {
            cmd.current_dir(dir);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Could not start Horizon's build tool: {e}"))?;

        let err_app = app2.clone();
        let stderr = child.stderr.take().map(|s| {
            std::thread::spawn(move || {
                let mut tail = VecDeque::with_capacity(TAIL);
                for line in BufReader::new(s).lines().map_while(Result::ok) {
                    let line = line.trim().to_string();
                    if line.is_empty() {
                        continue;
                    }
                    emit(&err_app, line.clone());
                    if tail.len() == TAIL {
                        tail.pop_front();
                    }
                    tail.push_back(line);
                }
                tail
            })
        });
        let mut out_tail: VecDeque<String> = VecDeque::with_capacity(TAIL);
        if let Some(out) = child.stdout.take() {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let line = line.trim().to_string();
                if line.is_empty() {
                    continue;
                }
                emit(&app2, line.clone());
                if out_tail.len() == TAIL {
                    out_tail.pop_front();
                }
                out_tail.push_back(line);
            }
        }
        let err_tail = stderr.and_then(|h| h.join().ok()).unwrap_or_default();
        let status = child.wait().map_err(|e| e.to_string())?;
        if status.success() {
            return Ok(());
        }
        let reason = err_tail
            .back()
            .or_else(|| out_tail.back())
            .cloned()
            .unwrap_or_else(|| format!("exit {status}"));
        Err(format!("The native build failed: {reason}"))
    })
    .await
    .map_err(|e| e.to_string())??;

    // Follow the new native build instead of an older pick.
    let _ = std::fs::remove_file(official_choice_file(&state));
    emit(&app, "Native mods built");
    Ok(status_of(&state))
}
