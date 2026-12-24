//! Checks and repairs the game files an instance launches from.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use gl_java::repair::{self, Check, Part, State};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::launch::{ensure_java_version_ready, launch_target, runtime_roots, LaunchTarget};
use crate::state::AppState;

pub const REPAIR_PROGRESS_EVENT: &str = "repair-progress";

#[derive(Serialize)]
pub struct RepairReport {
    pub instance_name: String,
    pub parts: Vec<Part>,
    pub damaged: usize,
    pub download_bytes: u64,
    /// Glacier can't fix everything; the loader has to be installed again.
    pub reinstall_loader: bool,
    /// Never downloaded, so there is nothing to check yet.
    pub not_installed: bool,
}

#[derive(Clone, Serialize)]
struct Progress<'a> {
    instance_id: &'a str,
    /// `check` or `download`.
    stage: &'static str,
    done: usize,
    total: usize,
}

/// The last check, so Repair starts at once instead of hashing it all again.
static LAST: Mutex<Option<(String, Check)>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

struct Busy;
impl Busy {
    fn start() -> Result<Self, String> {
        match BUSY.swap(true, Ordering::SeqCst) {
            true => Err("Glacier is already checking game files.".into()),
            false => Ok(Self),
        }
    }
}
impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::SeqCst);
    }
}

struct Target {
    name: String,
    launch: LaunchTarget,
    search: gl_java::JavaSearch,
}

fn target(app: &AppHandle, instance_id: &str) -> Result<Target, String> {
    let state = app.state::<AppState>();
    let settings = gl_settings::load().map_err(|e| e.to_string())?;
    let svc = state
        .java_instances
        .lock()
        .map_err(|_| "The instance list is unavailable. Restart the launcher.")?;
    let inst = svc
        .get(instance_id)
        .ok_or("That instance no longer exists.")?;
    let launch = launch_target(&inst, svc.root_dir(), &settings.java_active_version)?;
    let explicit = inst
        .settings
        .java_path
        .clone()
        .filter(|p| !p.trim().is_empty())
        .or(Some(settings.java_runtime_path).filter(|p| !p.is_empty()))
        .map(PathBuf::from);
    Ok(Target {
        name: inst.name,
        search: gl_java::JavaSearch {
            explicit,
            runtimes_roots: runtime_roots(svc.root_dir()),
            bundled_root: Some(launch.mc_dir.join("runtime")),
            required_major: 0,
        },
        launch,
    })
}

fn progress(app: &AppHandle, id: &str, stage: &'static str, done: usize, total: usize) {
    // A few hundred events are enough for a smooth bar.
    if done != total && done % (total / 100).max(1) != 0 {
        return;
    }
    let _ = app.emit(
        REPAIR_PROGRESS_EVENT,
        Progress {
            instance_id: id,
            stage,
            done,
            total,
        },
    );
}

async fn run_check(app: &AppHandle, id: &str) -> Result<RepairReport, String> {
    let mut target = target(app, id)?;
    let LaunchTarget { version_id, mc_dir } = &target.launch;
    let http = app.state::<AppState>().http.clone();

    if let Some(broken) = gl_java::launcher::broken_version_in_chain(version_id, mc_dir) {
        // Without the version's own list there is nothing to compare with.
        let not_installed = !mc_dir.join("versions").join(&broken).exists();
        return Ok(RepairReport {
            instance_name: target.name,
            parts: vec![Part {
                id: "game",
                label: "Game".into(),
                detail: if not_installed {
                    format!("Minecraft {broken} is not downloaded yet")
                } else {
                    format!("Minecraft {broken} is not installed completely")
                },
                state: State::Damaged,
                damaged: 1,
            }],
            damaged: 1,
            download_bytes: 0,
            reinstall_loader: false,
            not_installed,
        });
    }

    let (handle, key) = (app.clone(), id.to_string());
    let check = repair::check(&http, mc_dir, version_id, move |done, total| {
        progress(&handle, &key, "check", done, total)
    })
    .await
    .map_err(|e| format!("Couldn't check the files: {e}"))?;

    let mut parts = check.parts.clone();
    if let Ok(profile) = gl_java::launcher::read_version_profile(version_id, mc_dir) {
        target.search.required_major = gl_java::required_major(&profile);
    }
    let search = target.search.clone();
    let java = tauri::async_runtime::spawn_blocking(move || java_part(&search))
        .await
        .map_err(|e| e.to_string())?;
    parts.push(java);

    let report = RepairReport {
        instance_name: target.name,
        damaged: parts.iter().map(|p| p.damaged).sum(),
        parts,
        download_bytes: check.download_bytes,
        reinstall_loader: check.reinstall_loader,
        not_installed: false,
    };
    if let Ok(mut last) = LAST.lock() {
        *last = Some((id.to_string(), check));
    }
    Ok(report)
}

/// Starts Java once: a damaged one is found, but can't answer.
fn java_part(search: &gl_java::JavaSearch) -> Part {
    let wanted = search.required_major;
    let part = |detail: &str, state, damaged| Part {
        id: "java",
        label: format!("Java {wanted}"),
        detail: detail.into(),
        state,
        damaged,
    };
    let Some(found) = gl_java::resolve_java(search) else {
        return part("Is not installed yet", State::Damaged, 1);
    };
    let java = found.javaw.with_file_name("java.exe");
    let java = if java.is_file() { java } else { found.javaw };
    let mut cmd = std::process::Command::new(java);
    cmd.arg("-version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    match cmd.output() {
        Ok(out) if out.status.success() => part("Starts and answers", State::Fine, 0),
        _ => part(
            "Does not start. Choose another Java for this instance",
            State::NotChecked,
            0,
        ),
    }
}

#[tauri::command]
pub async fn check_game_files(app: AppHandle, instance_id: String) -> Result<RepairReport, String> {
    let _busy = Busy::start()?;
    run_check(&app, &instance_id).await
}

/// Downloads what is damaged and checks again.
#[tauri::command]
pub async fn repair_game_files(
    app: AppHandle,
    instance_id: String,
) -> Result<RepairReport, String> {
    let _busy = Busy::start()?;
    // Libraries and sounds are shared by all instances.
    if !app.state::<AppState>().java_processes.list().is_empty() {
        return Err("Close every running Java game first: they share these files.".into());
    }
    let mut target = target(&app, &instance_id)?;
    let LaunchTarget { version_id, mc_dir } = &target.launch;
    let http = app.state::<AppState>().http.clone();

    if gl_java::launcher::broken_version_in_chain(version_id, mc_dir).is_some() {
        ensure_java_version_ready(&app, mc_dir, version_id).await?;
    }
    // Kept until the new check replaces it: a failed download can be tried again.
    let last = LAST.lock().ok().and_then(|l| l.clone());
    if let Some((_, check)) = last.filter(|(id, _)| *id == instance_id) {
        repair::repair(&http, mc_dir, &check, |done, total| {
            progress(&app, &instance_id, "download", done, total)
        })
        .await
        .map_err(|e| format!("Couldn't download every file: {e}"))?;
    }
    if let Ok(profile) = gl_java::launcher::read_version_profile(version_id, mc_dir) {
        target.search.required_major = gl_java::required_major(&profile);
        gl_java::ensure_java(&target.search, |_| {})
            .await
            .map_err(|e| e.to_string())?;
    }
    run_check(&app, &instance_id).await
}
