//! After a Java game stopped by itself: why, what can be done about it, doing
//! it, and undoing it again.
//!
//! Reading the log is `gl_java::crash`; this module adds what a fix needs
//! (other versions of a mod, how much memory the PC has) and keeps the old
//! state so every fix can be taken back.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gl_download::DownloadRequest;
use gl_java::crash::{Cause, Diagnosis};
use gl_java::mod_analyzer::{self, ModInfo};
use gl_java::models::InstanceSettings;
use gl_java::{mod_provenance, ModProvenance, ModSource};
use gl_modpack::models::MrVersion;
use gl_modpack::ModrinthClient;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::state::AppState;

/// Longest log worth reading: the reason is at the end of it.
const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
/// A game that stops this soon with an error never got going.
const STARTUP_SECS: u64 = 90;
const KEEP_UNDO: usize = 5;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FixAction {
    /// Replaces `file` with `version`; without `file` it is only added.
    InstallMod {
        file: Option<String>,
        project_id: String,
        version: Box<MrVersion>,
        /// The mod id the file must have. Set for a missing mod, whose project
        /// is only found by name.
        #[serde(default)]
        must_be: Option<String>,
    },
    TurnModOff {
        file: String,
    },
    RaiseMemory {
        max_mb: i32,
    },
    /// Forgets the Java chosen by hand, so the right one is found by itself.
    AutoJava,
    /// Opens the file check; nothing for the backend to do.
    Repair,
}

#[derive(Debug, Clone, Serialize)]
pub struct Fix {
    pub label: String,
    pub detail: String,
    pub action: FixAction,
}

#[derive(Debug, Clone, Serialize)]
pub struct CrashReport {
    pub instance_id: String,
    pub instance_name: String,
    pub diagnosis: Diagnosis,
    /// Best first.
    pub fixes: Vec<Fix>,
    pub log_path: Option<String>,
    pub exit_code: Option<i32>,
}

/// Why `instance_id` stopped, or `None` when that doesn't look like a crash:
/// it ended normally, the player stopped it, or it ran fine and was closed by
/// something else.
#[tauri::command]
pub async fn diagnose_crash(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<Option<CrashReport>, String> {
    let Some(run) = state.java_processes.last_run(&instance_id) else {
        return Ok(None);
    };
    if run.exit_code == Some(0) {
        return Ok(None);
    }
    let Some(instance) = lock(&state)?.get(&instance_id) else {
        return Ok(None);
    };
    let dir = PathBuf::from(&instance.directory);
    let game = super::java_mods::game_version(&state, &instance_id).unwrap_or_default();

    let (report, game_for_mods, lines) = (dir.clone(), game.clone(), run.log.join("\n"));
    let started = run.started_at;
    let (crash_file, log_file, text, mods) = tauri::async_runtime::spawn_blocking(move || {
        let crash_file = newest_since(&report.join("crash-reports"), "crash-", started)
            .or_else(|| newest_since(&report, "hs_err_pid", started));
        let log_file = Some(report.join("logs").join("latest.log")).filter(|p| p.is_file());
        // The game's own words last: what is found first in them counts.
        let mut text = crash_file.as_deref().map(read_tail).unwrap_or_default();
        text.push('\n');
        text.push_str(&lines);
        let mut mods = mod_analyzer::analyze_dir(&report.join("mods"));
        mod_analyzer::mark_misfits(&mut mods, &game_for_mods);
        (crash_file, log_file, text, mods)
    })
    .await
    .map_err(|e| e.to_string())?;

    let diagnosis = gl_java::crash::diagnose(&text, &mods, &game);
    let failed_to_start = run.played_secs < STARTUP_SECS;
    if diagnosis.cause == Cause::Unknown && crash_file.is_none() && !failed_to_start {
        return Ok(None);
    }

    let fixes = find_fixes(&state, &instance, &mods.mods, &diagnosis).await;
    Ok(Some(CrashReport {
        instance_id,
        instance_name: instance.name,
        diagnosis,
        fixes,
        log_path: crash_file
            .or(log_file)
            .map(|p| p.to_string_lossy().into_owned()),
        exit_code: run.exit_code,
    }))
}

async fn find_fixes(
    state: &State<'_, AppState>,
    instance: &gl_java::JavaInstance,
    mods: &[ModInfo],
    d: &Diagnosis,
) -> Vec<Fix> {
    let mut fixes = Vec::new();
    let culprit = d
        .mod_file
        .as_ref()
        .and_then(|f| mods.iter().find(|m| &m.file_name == f));
    let mods_dir = Path::new(&instance.directory).join("mods");
    let target = super::java_mods::mod_target(state, &instance.id).ok();
    let api = ModrinthClient::new(state.http.clone());
    // No connection must not keep the dialog away.
    let patience = Duration::from_secs(8);

    match d.cause {
        Cause::MissingMod => {
            if let (Some(id), Some(target)) = (&d.needs, &target) {
                // The other mod can be here already, but turned off.
                let found = tokio::time::timeout(patience, async {
                    let version = api
                        .versions_for(id, target)
                        .await
                        .ok()?
                        .into_iter()
                        .next()?;
                    let title = api.get_project_title(id).await.ok().flatten();
                    Some((version, title.unwrap_or_else(|| id.clone())))
                })
                .await
                .ok()
                .flatten();
                if let Some((version, title)) = found {
                    let old = mods
                        .iter()
                        .find(|m| !m.disabled && m.mod_id.eq_ignore_ascii_case(id));
                    fixes.push(Fix {
                        label: format!("Install {title}"),
                        detail: version.name.clone(),
                        action: FixAction::InstallMod {
                            file: old.map(|m| m.file_name.clone()),
                            project_id: id.clone(),
                            version: Box::new(version),
                            must_be: Some(id.clone()),
                        },
                    });
                }
            }
        }
        Cause::WrongGameVersion | Cause::ModFailed | Cause::DamagedFile => {
            if let (Some(m), Some(target)) = (culprit, &target) {
                let other = tokio::time::timeout(
                    patience,
                    other_version(&api, &mods_dir, m, target, d.cause),
                )
                .await
                .ok()
                .flatten();
                if let Some((project_id, version)) = other {
                    let (label, detail) = if d.cause == Cause::DamagedFile {
                        ("Download it again".to_string(), version.name.clone())
                    } else {
                        (
                            "Install the version that fits".to_string(),
                            format!("{} for {}", version.name, target.game),
                        )
                    };
                    fixes.push(Fix {
                        label,
                        detail,
                        action: FixAction::InstallMod {
                            file: Some(m.file_name.clone()),
                            project_id,
                            version: Box::new(version),
                            must_be: None,
                        },
                    });
                }
            }
            if d.cause == Cause::DamagedFile && culprit.is_none() {
                fixes.push(Fix {
                    label: "Check the game files".into(),
                    detail: "Finds damaged files and downloads only those again".into(),
                    action: FixAction::Repair,
                });
            }
        }
        Cause::OutOfMemory => {
            let total = super::launch::ram_mb().map(|(total, _)| total as i32);
            let current = current_max(instance);
            if let Some(max_mb) = next_memory(current, total) {
                fixes.push(Fix {
                    label: format!("Give it {} memory", in_gb(max_mb)),
                    detail: format!("{} becomes {}", in_gb(current), in_gb(max_mb)),
                    action: FixAction::RaiseMemory { max_mb },
                });
            }
        }
        Cause::WrongJava => {
            if instance.settings.java_path.is_some() {
                fixes.push(Fix {
                    label: "Let Glacier choose Java".into(),
                    detail: "The right one is found or downloaded when you play".into(),
                    action: FixAction::AutoJava,
                });
            }
        }
        Cause::Graphics | Cause::Unknown => {}
    }

    if let Some(m) = culprit {
        let needed_by = mods
            .iter()
            .filter(|o| !o.disabled && o.required_deps.contains(&m.mod_id))
            .count();
        fixes.push(Fix {
            label: format!("Turn {} off", m.name),
            detail: match needed_by {
                0 => "The game starts without it".into(),
                1 => "1 mod needs it and stops working too".into(),
                n => format!("{n} mods need it and stop working too"),
            },
            action: FixAction::TurnModOff {
                file: m.file_name.clone(),
            },
        });
    }
    fixes
}

/// Another file of the same project that fits `target`: the newest one, or
/// the very same version when only the file is damaged.
async fn other_version(
    api: &ModrinthClient,
    mods_dir: &Path,
    m: &ModInfo,
    target: &gl_modpack::ModTarget,
    cause: Cause,
) -> Option<(String, MrVersion)> {
    let known = mod_provenance::load(mods_dir)
        .mods
        .get(&m.file_name)
        .filter(|p| matches!(p.source, ModSource::Modrinth) && !p.project_id.is_empty())
        .cloned();
    let path = mods_dir.join(&m.file_name);
    let hash = tauri::async_runtime::spawn_blocking(move || gl_modpack::sha1_hex_file(&path).ok())
        .await
        .ok()
        .flatten()?;
    let (project_id, found) = match known {
        Some(p) if cause == Cause::DamagedFile => {
            let same = api.get_version(&p.version_id).await.ok().flatten()?;
            (p.project_id, same)
        }
        Some(p) => {
            let newest = api.versions_for(&p.project_id, target).await.ok()?;
            (p.project_id, newest.into_iter().next()?)
        }
        // Dropped in by hand: Modrinth knows its files by their hash.
        None => {
            let loaders: Vec<String> = target.loaders().iter().map(|l| l.to_string()).collect();
            let version = api
                .get_update_for_hash(&hash, &loaders, std::slice::from_ref(&target.game))
                .await
                .ok()
                .flatten()?;
            (String::new(), version)
        }
    };
    (!found.sha1.eq_ignore_ascii_case(&hash)).then_some((project_id, found))
}

/// What a fix changed, kept in the instance's `glacier-undo` folder.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Undo {
    pub id: String,
    /// Unix seconds.
    pub at: u64,
    /// For example "Fabric API was replaced".
    pub label: String,
    change: Change,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Change {
    Mod {
        /// The old jar, kept in the undo folder under its own name.
        old: Option<String>,
        old_source: Option<ModProvenance>,
        new: String,
    },
    ModOff {
        file: String,
    },
    Settings {
        settings: Box<InstanceSettings>,
        min_ram_mb: i32,
        max_ram_mb: i32,
    },
}

fn undo_dir(instance_dir: &Path) -> PathBuf {
    instance_dir.join("glacier-undo")
}

fn undo_file(instance_dir: &Path) -> PathBuf {
    undo_dir(instance_dir).join("undo.json")
}

fn load_undo(instance_dir: &Path) -> Vec<Undo> {
    gl_persistence::load::<Vec<Undo>>(&undo_file(instance_dir))
        .ok()
        .flatten()
        .map(|e| e.data)
        .unwrap_or_default()
}

fn save_undo(instance_dir: &Path, list: &Vec<Undo>) -> Result<(), String> {
    std::fs::create_dir_all(undo_dir(instance_dir)).map_err(|e| e.to_string())?;
    gl_persistence::save(&undo_file(instance_dir), 1, list).map_err(|e| e.to_string())
}

fn remember(instance_dir: &Path, id: String, label: String, change: Change) -> Result<(), String> {
    let mut list = load_undo(instance_dir);
    list.insert(
        0,
        Undo {
            id,
            at: now(),
            label,
            change,
        },
    );
    for old in list.split_off(list.len().min(KEEP_UNDO)) {
        let _ = std::fs::remove_dir_all(undo_dir(instance_dir).join(&old.id));
    }
    save_undo(instance_dir, &list)
}

#[tauri::command]
pub async fn apply_crash_fix(
    state: State<'_, AppState>,
    instance_id: String,
    action: FixAction,
) -> Result<String, String> {
    refuse_while_running(&state, &instance_id)?;
    let instance = lock(&state)?
        .get(&instance_id)
        .ok_or("That instance no longer exists.")?;
    let dir = PathBuf::from(&instance.directory);
    let mods_dir = dir.join("mods");
    let id = new_id();

    match action {
        FixAction::InstallMod {
            file,
            project_id,
            version,
            must_be,
        } => {
            let new = super::safe_file_name(&version.file_name)?.to_string();
            let old = file.map(|f| existing_jar(&mods_dir, &f)).transpose()?;
            // Beside the mods first, so a failed download changes nothing.
            let store = undo_dir(&dir).join(&id);
            std::fs::create_dir_all(&store).map_err(|e| e.to_string())?;
            let fresh = store.join(format!("{new}.new"));
            if !version.url.starts_with("https://") {
                return Err(format!("{new} has no safe download address."));
            }
            let req = DownloadRequest::new(version.url.clone(), fresh.clone())
                .with_label(new.clone())
                .with_published_hashes("", &version.sha1);
            let done = state.downloads.submit(req).join().await;
            if let Err(e) = done {
                let _ = std::fs::remove_dir_all(&store);
                return Err(format!("Couldn't download {new}: {e}"));
            }
            if let Some(wanted) = must_be {
                let jar = store.join(&new);
                let is_it = std::fs::rename(&fresh, &jar).is_ok() && is_mod(&jar, &wanted);
                if !is_it || std::fs::rename(&jar, &fresh).is_err() {
                    let _ = std::fs::remove_dir_all(&store);
                    return Err(format!(
                        "{new} is another mod than the \"{wanted}\" the game asked for, so nothing was changed. Look for it in Mods."
                    ));
                }
            }
            let old_source = old
                .as_ref()
                .and_then(|o| mod_provenance::load(&mods_dir).mods.get(o).cloned());
            if let Err(e) = swap_mod(&mods_dir, &store, old.as_deref(), &fresh, &new) {
                let _ = std::fs::remove_dir_all(&store);
                return Err(e);
            }
            if let Some(old) = &old {
                let _ = mod_provenance::remove(&mods_dir, old);
            }
            let _ = mod_provenance::record(
                &mods_dir,
                ModProvenance {
                    filename: new.clone(),
                    source: ModSource::Modrinth,
                    project_id,
                    version_id: version.id.clone(),
                    sha1: version.sha1.clone(),
                },
            );
            let label = match &old {
                Some(old) => format!("{old} was replaced by {new}"),
                None => format!("{new} was installed"),
            };
            remember(
                &dir,
                id,
                label.clone(),
                Change::Mod {
                    old,
                    old_source,
                    new,
                },
            )?;
            Ok(format!("{label}."))
        }
        FixAction::TurnModOff { file } => {
            let file = existing_jar(&mods_dir, &file)?;
            let off = mod_analyzer::set_mod_enabled(&mods_dir, &file, false)
                .map_err(|e| format!("Couldn't turn {file} off: {e}"))?;
            let label = format!("{file} was turned off");
            remember(&dir, id, label.clone(), Change::ModOff { file: off })?;
            Ok(format!("{label}."))
        }
        FixAction::RaiseMemory { max_mb } => {
            let total = super::launch::ram_mb().map(|(total, _)| total as i32);
            if next_memory(current_max(&instance), total) != Some(max_mb) {
                return Err("This PC can't give the game that much memory.".into());
            }
            let mut settings = instance.settings.clone();
            let min = settings.memory.map_or(instance.min_ram_mb, |(min, _)| min);
            settings.memory = Some((min.min(max_mb), max_mb));
            let label = format!("Memory was raised to {}", in_gb(max_mb));
            change_settings(&state, &instance, settings, id, label)
        }
        FixAction::AutoJava => {
            let mut settings = instance.settings.clone();
            settings.java_path = None;
            let label = "Java is chosen by Glacier again".to_string();
            change_settings(&state, &instance, settings, id, label)
        }
        FixAction::Repair => Err("Open the file check for that.".into()),
    }
}

fn change_settings(
    state: &State<'_, AppState>,
    instance: &gl_java::JavaInstance,
    settings: InstanceSettings,
    id: String,
    label: String,
) -> Result<String, String> {
    lock(state)?
        .set_instance_settings(&instance.id, settings)
        .map_err(|e| e.to_string())?;
    remember(
        Path::new(&instance.directory),
        id,
        label.clone(),
        Change::Settings {
            settings: Box::new(instance.settings.clone()),
            min_ram_mb: instance.min_ram_mb,
            max_ram_mb: instance.max_ram_mb,
        },
    )?;
    Ok(format!("{label}."))
}

/// Whether the jar is, or provides, the mod `id`.
fn is_mod(jar: &Path, id: &str) -> bool {
    mod_analyzer::analyze(&[jar.to_path_buf()])
        .mods
        .iter()
        .any(|m| {
            m.mod_id.eq_ignore_ascii_case(id)
                || m.provides.iter().any(|p| p.eq_ignore_ascii_case(id))
                // Fabric API is asked for by the names of its parts too.
                || (m.mod_id == "fabric-api" && id.starts_with("fabric-"))
        })
}

/// Puts `fresh` into the mods folder as `new` and keeps `old` in `store`. On
/// failure the mods folder is as it was.
fn swap_mod(
    mods_dir: &Path,
    store: &Path,
    old: Option<&str>,
    fresh: &Path,
    new: &str,
) -> Result<(), String> {
    std::fs::create_dir_all(mods_dir).map_err(|e| e.to_string())?;
    let dest = mods_dir.join(new);
    if dest.exists() && old != Some(new) {
        return Err(format!("{new} is already in the mods folder."));
    }
    if let Some(old) = old {
        std::fs::rename(mods_dir.join(old), store.join(old))
            .map_err(|e| format!("Couldn't move {old} away: {e}"))?;
    }
    std::fs::rename(fresh, &dest).map_err(|e| {
        if let Some(old) = old {
            let _ = std::fs::rename(store.join(old), mods_dir.join(old));
        }
        format!("Couldn't put {new} in place: {e}")
    })
}

/// The changes that can be taken back, newest first.
#[tauri::command(async)]
pub fn list_crash_undo(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<Vec<serde_json::Value>, String> {
    let instance = lock(&state)?
        .get(&instance_id)
        .ok_or("That instance no longer exists.")?;
    Ok(load_undo(Path::new(&instance.directory))
        .into_iter()
        .map(|u| serde_json::json!({ "id": u.id, "at": u.at, "label": u.label }))
        .collect())
}

#[tauri::command(async)]
pub fn undo_crash_fix(
    state: State<'_, AppState>,
    instance_id: String,
    undo_id: String,
) -> Result<String, String> {
    refuse_while_running(&state, &instance_id)?;
    let svc = lock(&state)?;
    let instance = svc
        .get(&instance_id)
        .ok_or("That instance no longer exists.")?;
    let dir = PathBuf::from(&instance.directory);
    let mut list = load_undo(&dir);
    let at = list
        .iter()
        .position(|u| u.id == undo_id)
        .ok_or("That change can't be undone any more.")?;
    match &list[at].change {
        Change::Settings {
            settings,
            min_ram_mb,
            max_ram_mb,
        } => {
            svc.set_instance_settings(&instance_id, (**settings).clone())
                .and_then(|()| svc.set_ram(&instance_id, *min_ram_mb, *max_ram_mb))
                .map_err(|e| e.to_string())?;
        }
        other => undo_files(&dir, &undo_id, other)?,
    }
    let done = list.remove(at);
    save_undo(&dir, &list)?;
    let _ = std::fs::remove_dir(undo_dir(&dir).join(&done.id));
    Ok(format!("Undone: {}.", done.label))
}

fn undo_files(instance_dir: &Path, id: &str, change: &Change) -> Result<(), String> {
    let mods_dir = instance_dir.join("mods");
    match change {
        Change::ModOff { file } => {
            if !mods_dir.join(file).is_file() {
                return Err(format!("{file} is no longer in the mods folder."));
            }
            mod_analyzer::set_mod_enabled(&mods_dir, file, true)
                .map(drop)
                .map_err(|e| e.to_string())
        }
        Change::Mod {
            old,
            old_source,
            new,
        } => {
            let kept = old
                .as_ref()
                .map(|old| (undo_dir(instance_dir).join(id).join(old), old));
            if let Some((path, old)) = &kept {
                if !path.is_file() {
                    return Err(format!("The old file {old} is gone."));
                }
                if old != &new && mods_dir.join(old).exists() {
                    return Err(format!("{old} is already in the mods folder."));
                }
            }
            for name in [new.clone(), format!("{new}.disabled")] {
                gl_persistence::recycle(&mods_dir.join(name)).map_err(|e| e.to_string())?;
            }
            let _ = mod_provenance::remove(&mods_dir, new);
            if let Some((path, old)) = kept {
                std::fs::rename(path, mods_dir.join(old)).map_err(|e| e.to_string())?;
                if let Some(source) = old_source {
                    let _ = mod_provenance::record(&mods_dir, source.clone());
                }
            }
            Ok(())
        }
        Change::Settings { .. } => Ok(()),
    }
}

fn lock<'a>(
    state: &'a State<'_, AppState>,
) -> Result<std::sync::MutexGuard<'a, gl_java::InstanceService>, String> {
    state
        .java_instances
        .lock()
        .map_err(|_| "The instance list is unavailable. Restart the launcher.".to_string())
}

fn refuse_while_running(state: &State<'_, AppState>, id: &str) -> Result<(), String> {
    match state.java_processes.pid_of(id) {
        Some(_) => Err("Close the game first.".into()),
        None => Ok(()),
    }
}

/// `name` when it is a jar that lies directly in the mods folder.
fn existing_jar(mods_dir: &Path, name: &str) -> Result<String, String> {
    let name = super::safe_file_name(name)?.to_string();
    if !name.to_ascii_lowercase().ends_with(".jar") || !mods_dir.join(&name).is_file() {
        return Err(format!("{name} is no longer in the mods folder."));
    }
    Ok(name)
}

fn current_max(instance: &gl_java::JavaInstance) -> i32 {
    let global = || gl_settings::load().map(|s| s.java_max_ram_mb).unwrap_or(0);
    [
        instance.settings.memory.map_or(0, |(_, max)| max),
        instance.max_ram_mb,
        global(),
    ]
    .into_iter()
    .find(|m| *m > 0)
    .unwrap_or(4096)
}

/// 2 GB more, but never over 70% of what the PC has: Windows and the graphics
/// driver need the rest.
fn next_memory(current: i32, total: Option<i32>) -> Option<i32> {
    let most = total.map_or(8192, |t| t / 10 * 7) / 512 * 512;
    let next = (current + 2048).min(most);
    (next >= current + 512).then_some(next)
}

fn in_gb(mb: i32) -> String {
    let gb = f64::from(mb) / 1024.0;
    if gb.fract() == 0.0 {
        format!("{gb:.0} GB")
    } else {
        format!("{gb:.1} GB")
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn new_id() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
        .to_string()
}

/// The newest file whose name starts with `prefix`, written in this session.
fn newest_since(dir: &Path, prefix: &str, started: u64) -> Option<PathBuf> {
    let since = UNIX_EPOCH + Duration::from_secs(started);
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .filter(|(at, _)| *at >= since)
        .max_by_key(|(at, _)| *at)
        .map(|(_, path)| path)
}

fn read_tail(path: &Path) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let read = || -> std::io::Result<Vec<u8>> {
        let mut file = std::fs::File::open(path)?;
        let len = file.metadata()?.len();
        file.seek(SeekFrom::Start(len.saturating_sub(MAX_LOG_BYTES)))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    String::from_utf8_lossy(&read().unwrap_or_default()).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path().join("mods");
        let store = undo_dir(tmp.path()).join("1");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::create_dir_all(&store).unwrap();
        (tmp, mods, store)
    }

    #[test]
    fn a_replaced_mod_comes_back_with_undo() {
        let (tmp, mods, store) = setup();
        std::fs::write(mods.join("a-1.jar"), "old").unwrap();
        let fresh = store.join("a-2.jar.new");
        std::fs::write(&fresh, "new").unwrap();
        swap_mod(&mods, &store, Some("a-1.jar"), &fresh, "a-2.jar").unwrap();
        assert!(!mods.join("a-1.jar").exists());
        assert_eq!(std::fs::read(mods.join("a-2.jar")).unwrap(), b"new");

        let change = Change::Mod {
            old: Some("a-1.jar".into()),
            old_source: None,
            new: "a-2.jar".into(),
        };
        remember(tmp.path(), "1".into(), "x".into(), change).unwrap();
        let list = load_undo(tmp.path());
        undo_files(tmp.path(), "1", &list[0].change).unwrap();
        assert_eq!(std::fs::read(mods.join("a-1.jar")).unwrap(), b"old");
        assert!(!mods.join("a-2.jar").exists());
    }

    #[test]
    fn the_same_file_name_can_be_replaced_and_undone() {
        let (tmp, mods, store) = setup();
        std::fs::write(mods.join("a.jar"), "damaged").unwrap();
        let fresh = store.join("a.jar.new");
        std::fs::write(&fresh, "good").unwrap();
        swap_mod(&mods, &store, Some("a.jar"), &fresh, "a.jar").unwrap();
        assert_eq!(std::fs::read(mods.join("a.jar")).unwrap(), b"good");
        let change = Change::Mod {
            old: Some("a.jar".into()),
            old_source: None,
            new: "a.jar".into(),
        };
        undo_files(tmp.path(), "1", &change).unwrap();
        assert_eq!(std::fs::read(mods.join("a.jar")).unwrap(), b"damaged");
    }

    #[test]
    fn a_failed_swap_leaves_the_mods_folder_as_it_was() {
        let (_tmp, mods, store) = setup();
        std::fs::write(mods.join("a-1.jar"), "old").unwrap();
        let missing = store.join("nothing.new");
        assert!(swap_mod(&mods, &store, Some("a-1.jar"), &missing, "a-2.jar").is_err());
        assert_eq!(std::fs::read(mods.join("a-1.jar")).unwrap(), b"old");

        // Never over another mod that happens to have the new name.
        std::fs::write(mods.join("a-2.jar"), "other").unwrap();
        std::fs::write(&missing, "new").unwrap();
        assert!(swap_mod(&mods, &store, Some("a-1.jar"), &missing, "a-2.jar").is_err());
        assert_eq!(std::fs::read(mods.join("a-2.jar")).unwrap(), b"other");
    }

    #[test]
    fn undo_keeps_only_the_last_changes_and_their_files() {
        let (tmp, _, _) = setup();
        for i in 0..KEEP_UNDO + 2 {
            std::fs::create_dir_all(undo_dir(tmp.path()).join(i.to_string())).unwrap();
            let change = Change::ModOff { file: "x".into() };
            remember(tmp.path(), i.to_string(), i.to_string(), change).unwrap();
        }
        let ids: Vec<String> = load_undo(tmp.path()).into_iter().map(|u| u.id).collect();
        assert_eq!(ids, ["6", "5", "4", "3", "2"]);
        assert!(!undo_dir(tmp.path()).join("0").exists());
        assert!(undo_dir(tmp.path()).join("6").exists());
    }

    #[test]
    fn memory_never_takes_the_whole_pc() {
        assert_eq!(next_memory(2048, Some(8192)), Some(4096));
        assert_eq!(next_memory(4096, Some(8192)), Some(5632));
        assert_eq!(next_memory(5632, Some(8192)), None);
        assert_eq!(next_memory(4096, Some(32768)), Some(6144));
        assert_eq!(next_memory(4096, None), Some(6144));
    }

    #[test]
    fn only_reports_from_this_session_count() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("crash-1.txt"), "x").unwrap();
        assert!(newest_since(tmp.path(), "crash-", now() - 60).is_some());
        assert!(newest_since(tmp.path(), "crash-", now() + 60).is_none());
        assert!(newest_since(tmp.path(), "hs_err", 0).is_none());
    }
}
