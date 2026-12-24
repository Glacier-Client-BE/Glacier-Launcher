//! Copies worlds and packs between Bedrock instances.
//!
//! The active instance's data is in the live game folders (its own directory
//! is an old snapshot); every other instance keeps the managed folders inside
//! its directory. `live` resolves one live folder by name, because pack and
//! world folders can sit under different accounts.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::error::{BedrockError, IoContext, Result};
use crate::instance::BedrockInstanceService;
use crate::model::BedrockInstance;
use crate::pack::{is_packed, manifest_text};
use crate::util::write_atomic;

/// Name of a live managed folder (`"minecraftWorlds"`) to its path.
pub type LiveDirs<'a> = &'a dyn Fn(&str) -> PathBuf;

const WORLDS: &str = "minecraftWorlds";
const PACK_FOLDERS: &[&str] = &[
    "resource_packs",
    "behavior_packs",
    "skin_packs",
    "development_resource_packs",
    "development_behavior_packs",
    "development_skin_packs",
];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CopiedWorld {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct PackCopyReport {
    /// Names of the packs that were copied.
    pub copied: Vec<String>,
    /// Names of the packs the target already had.
    pub skipped: Vec<String>,
}

fn refuse(message: impl Into<String>) -> BedrockError {
    BedrockError::LaunchFailed(message.into())
}

/// Copies a folder, failing on the first file that cannot be copied. Links and
/// junctions inside it are left out, never followed. `dest` must not exist.
pub(crate) fn copy_tree(source: &Path, dest: &Path) -> Result<()> {
    std::fs::create_dir(dest).ctx(dest)?;
    for entry in std::fs::read_dir(source).ctx(source)? {
        let from = entry.ctx(source)?.path();
        let meta = std::fs::symlink_metadata(&from).ctx(&from)?;
        if gl_persistence::is_link(&meta) {
            continue;
        }
        let Some(name) = from.file_name() else {
            continue;
        };
        let to = dest.join(name);
        if meta.is_dir() {
            copy_tree(&from, &to)?;
        } else {
            std::fs::copy(&from, &to).ctx(&from)?;
        }
    }
    Ok(())
}

/// A not-yet-existing folder to build a copy in, next to where it will end up.
pub(crate) fn staging_dir(parent: &Path) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    parent.join(format!(".gl-copying-{}-{nanos}", std::process::id()))
}

fn exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

fn free_folder(parent: &Path, base: &str) -> PathBuf {
    let mut path = parent.join(base);
    let mut n = 2;
    while exists(&path) {
        path = parent.join(format!("{base}-{n}"));
        n += 1;
    }
    path
}

/// Copies `source` into `parent` under a free folder name. `finish` can change
/// the copy before it gets its final name. A failure leaves nothing behind.
fn copy_into(
    source: &Path,
    parent: &Path,
    base: &str,
    finish: impl FnOnce(&Path) -> Result<()>,
) -> Result<PathBuf> {
    std::fs::create_dir_all(parent).ctx(parent)?;
    let staging = staging_dir(parent);
    let outcome = copy_tree(source, &staging)
        .and_then(|()| finish(&staging))
        .and_then(|()| {
            let dest = free_folder(parent, base);
            std::fs::rename(&staging, &dest).ctx(&dest)?;
            Ok(dest)
        });
    if outcome.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    outcome
}

fn folder_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Real (not linked) folders directly under `dir`.
fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !gl_persistence::is_link(&m))
        })
        .collect()
}

fn world_name(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("levelname.txt"))
        .ok()
        .map(|s| s.trim_start_matches('\u{feff}').trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| folder_name(dir))
}

/// Copies one world folder into `dest_worlds`. The source is only read.
pub fn copy_world(source: &Path, dest_worlds: &Path) -> Result<CopiedWorld> {
    if !source.join("level.dat").is_file() && !source.join("db").is_dir() {
        return Err(refuse("That folder is not a world."));
    }
    let taken: HashSet<String> = subfolders(dest_worlds)
        .iter()
        .map(|d| world_name(d).to_lowercase())
        .collect();
    let original = world_name(source);
    let mut name = original.clone();
    let mut n = 1;
    while taken.contains(&name.to_lowercase()) {
        name = if n == 1 {
            format!("{original} (copy)")
        } else {
            format!("{original} (copy {n})")
        };
        n += 1;
    }

    let base = format!("{}-copy", folder_name(source));
    let dest = copy_into(source, dest_worlds, &base, |staging| {
        // Without a levelname.txt the game would show the new folder name.
        if name == original && staging.join("levelname.txt").is_file() {
            return Ok(());
        }
        write_atomic(&staging.join("levelname.txt"), name.as_bytes())
    })?;
    Ok(CopiedWorld {
        name,
        path: dest.to_string_lossy().into_owned(),
    })
}

fn manifest_json(dir: &Path) -> Option<serde_json::Value> {
    let text = manifest_text(dir)?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// What makes two packs the same: manifest uuid + version. A manifest that
/// cannot be parsed (some have comments) only matches an identical file.
fn pack_key(dir: &Path) -> Option<Vec<u8>> {
    let parsed = manifest_json(dir).and_then(|json| {
        let header = json.get("header")?;
        let uuid = header.get("uuid")?.as_str()?.to_lowercase();
        let version = match header.get("version")? {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Array(parts) => parts
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("."),
            _ => return None,
        };
        Some(format!("{uuid} {version}").into_bytes())
    });
    parsed.or_else(|| manifest_text(dir).map(String::into_bytes))
}

fn pack_name(dir: &Path) -> String {
    manifest_json(dir)
        .and_then(|json| {
            let name = json.get("header")?.get("name")?.as_str()?.to_string();
            let placeholder = name.is_empty() || name.to_lowercase().starts_with("pack.");
            (!placeholder).then_some(name)
        })
        .unwrap_or_else(|| folder_name(dir))
}

fn installed_packs(dir: &Path) -> Vec<PathBuf> {
    let files = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| is_packed(p));
    subfolders(dir).into_iter().chain(files).collect()
}

/// Copies a `.mcpack` file under a free name.
fn copy_packed(source: &Path, parent: &Path) -> Result<()> {
    std::fs::create_dir_all(parent).ctx(parent)?;
    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    let ext = source.extension().unwrap_or_default().to_string_lossy();
    let mut dest = parent.join(folder_name(source));
    let mut n = 2;
    while exists(&dest) {
        dest = parent.join(format!("{stem}-{n}.{ext}"));
        n += 1;
    }
    let staging = staging_dir(parent);
    let outcome = std::fs::copy(source, &staging)
        .and_then(|_| std::fs::rename(&staging, &dest))
        .ctx(&dest);
    if outcome.is_err() {
        let _ = std::fs::remove_file(&staging);
    }
    outcome
}

/// Copies packs, each given with the managed folder it belongs to. Packs the
/// target already has are skipped. One that fails does not stop the others,
/// but makes the whole call report an error.
fn copy_pack_list(
    packs: &[(PathBuf, &str)],
    dest_dir: &dyn Fn(&str) -> PathBuf,
) -> Result<PackCopyReport> {
    let mut report = PackCopyReport::default();
    let mut failed = Vec::new();
    for (source, folder) in packs {
        let parent = dest_dir(folder);
        let name = pack_name(source);
        let key = pack_key(source);
        // Read again for each pack, so a repeat within one selection is skipped.
        if key.is_some() && installed_packs(&parent).iter().any(|d| pack_key(d) == key) {
            report.skipped.push(name);
            continue;
        }
        let copied = if source.is_file() {
            copy_packed(source, &parent)
        } else {
            copy_into(source, &parent, &folder_name(source), |_| Ok(())).map(drop)
        };
        match copied {
            Ok(()) => report.copied.push(name),
            Err(e) => failed.push(format!("{name} ({e})")),
        }
    }
    if failed.is_empty() {
        Ok(report)
    } else {
        Err(refuse(format!(
            "Copied {} and skipped {}, but these failed: {}",
            report.copied.len(),
            report.skipped.len(),
            failed.join("; ")
        )))
    }
}

/// Where an instance's copy of `folder` is right now.
fn instance_folder(
    instance: &BedrockInstance,
    active: &BedrockInstance,
    folder: &str,
    live: LiveDirs,
) -> PathBuf {
    if instance.id == active.id {
        live(folder)
    } else {
        Path::new(&instance.directory).join(folder)
    }
}

/// Accepts `path` only if it is a real folder directly inside one of the
/// `folders` of some instance. Returns that instance and folder name.
fn locate<'f>(
    service: &BedrockInstanceService,
    active: &BedrockInstance,
    path: &Path,
    folders: &[&'f str],
    live: LiveDirs,
) -> Result<(PathBuf, BedrockInstance, &'f str)> {
    let outside = || {
        refuse(format!(
            "Refusing to copy {}: it is not inside a Minecraft content folder.",
            path.display()
        ))
    };
    let meta = std::fs::symlink_metadata(path).map_err(|_| outside())?;
    let packed = is_packed(path) && !folders.contains(&WORLDS);
    if gl_persistence::is_link(&meta) || !(meta.is_dir() || packed) {
        return Err(outside());
    }
    let real = path.canonicalize().map_err(|_| outside())?;
    let parent = real.parent().ok_or_else(outside)?;
    for instance in service.instances() {
        for &folder in folders {
            let root = instance_folder(&instance, active, folder, live);
            if root.canonicalize().is_ok_and(|r| r == parent) {
                return Ok((real, instance, folder));
            }
        }
    }
    Err(outside())
}

fn target_of(service: &BedrockInstanceService, target_id: &str) -> Result<BedrockInstance> {
    service
        .instances()
        .into_iter()
        .find(|i| i.id.eq_ignore_ascii_case(target_id))
        .ok_or_else(|| BedrockError::InstanceNotFound(target_id.to_string()))
}

fn check_move(
    source: &BedrockInstance,
    target: &BedrockInstance,
    active: &BedrockInstance,
    game_running: bool,
) -> Result<()> {
    if source.id == target.id {
        return Err(refuse("Pick a different instance to copy to."));
    }
    if game_running && (source.id == active.id || target.id == active.id) {
        return Err(refuse("Close Minecraft first, then copy again."));
    }
    Ok(())
}

pub fn copy_world_to_instance(
    service: &BedrockInstanceService,
    world_path: &Path,
    target_id: &str,
    live: LiveDirs,
    game_running: bool,
) -> Result<CopiedWorld> {
    let active = service.active_instance()?;
    let target = target_of(service, target_id)?;
    let (source, owner, _) = locate(service, &active, world_path, &[WORLDS], live)?;
    check_move(&owner, &target, &active, game_running)?;
    copy_world(&source, &instance_folder(&target, &active, WORLDS, live))
}

pub fn copy_packs_to_instance(
    service: &BedrockInstanceService,
    pack_paths: &[String],
    target_id: &str,
    live: LiveDirs,
    game_running: bool,
) -> Result<PackCopyReport> {
    let active = service.active_instance()?;
    let target = target_of(service, target_id)?;
    // Every path is checked before the first one is copied.
    let mut packs = Vec::new();
    for path in pack_paths {
        let (source, owner, folder) =
            locate(service, &active, Path::new(path), PACK_FOLDERS, live)?;
        check_move(&owner, &target, &active, game_running)?;
        packs.push((source, folder));
    }
    copy_pack_list(&packs, &|folder| {
        instance_folder(&target, &active, folder, live)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(path: &Path, data: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }

    fn world(worlds: &Path, folder: &str, name: &str) -> PathBuf {
        let dir = worlds.join(folder);
        write(&dir.join("level.dat"), "data");
        write(&dir.join("levelname.txt"), name);
        write(&dir.join("db").join("000001.ldb"), "chunk");
        dir
    }

    fn pack(dir: &Path, uuid: &str, version: &str) -> PathBuf {
        write(
            &dir.join("manifest.json"),
            &format!(r#"{{"header":{{"name":"P","uuid":"{uuid}","version":{version}}}}}"#),
        );
        dir.to_path_buf()
    }

    fn count(dir: &Path) -> usize {
        fs::read_dir(dir).map(|d| d.count()).unwrap_or(0)
    }

    #[test]
    fn world_copy_keeps_the_source_and_gets_a_unique_name() {
        let tmp = tempfile::tempdir().unwrap();
        let source = world(&tmp.path().join("a"), "W", "Home");
        let dest = tmp.path().join("b");

        let first = copy_world(&source, &dest).unwrap();
        let second = copy_world(&source, &dest).unwrap();
        let third = copy_world(&source, &dest).unwrap();

        assert_eq!(first.name, "Home");
        assert_eq!(second.name, "Home (copy)");
        assert_eq!(third.name, "Home (copy 2)");
        assert_ne!(first.path, second.path);
        assert_eq!(world_name(Path::new(&second.path)), "Home (copy)");
        assert_eq!(world_name(&source), "Home");
        assert!(Path::new(&first.path).join("db/000001.ldb").is_file());
        assert_eq!(count(&dest), 3);
    }

    #[cfg(windows)]
    #[test]
    fn a_failed_copy_leaves_nothing_behind() {
        use std::os::windows::fs::OpenOptionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let source = world(&tmp.path().join("a"), "W", "Home");
        let dest = tmp.path().join("b");
        // No sharing: the copy of this file fails part way through.
        let _locked = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(source.join("level.dat"))
            .unwrap();

        assert!(copy_world(&source, &dest).is_err());
        assert_eq!(count(&dest), 0);
    }

    #[cfg(windows)]
    #[test]
    fn junctions_are_not_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let outside = tmp.path().join("outside");
        write(&outside.join("secret.txt"), "x");
        let source = world(&tmp.path().join("a"), "W", "Home");
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(source.join("link"))
            .arg(&outside)
            .output()
            .unwrap();
        assert!(made.status.success());

        let copy = copy_world(&source, &tmp.path().join("b")).unwrap();
        assert!(!Path::new(&copy.path).join("link").exists());
        assert!(outside.join("secret.txt").is_file());
    }

    #[test]
    fn packs_with_the_same_uuid_and_version_are_skipped() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        let dest = tmp.path().join("dest");
        pack(&dest.join("resource_packs/have"), "ABC", "[1,0,0]");
        let same = pack(&src.join("same"), "abc", "[1, 0, 0]");
        let newer = pack(&src.join("newer"), "abc", "[1,0,1]");
        let twin = pack(&src.join("twin"), "abc", r#""1.0.1""#);

        let packs = [
            (same, "resource_packs"),
            (newer, "resource_packs"),
            (twin, "resource_packs"),
        ];
        let report = copy_pack_list(&packs, &|f| dest.join(f)).unwrap();

        assert_eq!(report.copied.len(), 1);
        assert_eq!(report.skipped.len(), 2);
        assert_eq!(count(&dest.join("resource_packs")), 2);
    }

    #[test]
    fn copies_between_instances_use_live_folders_for_the_active_one() {
        let tmp = tempfile::tempdir().unwrap();
        // Worlds and packs under different accounts, as on real installs.
        let account = tmp.path().join("account");
        let shared = tmp.path().join("shared");
        let live = move |f: &str| {
            if f == WORLDS {
                account.join(f)
            } else {
                shared.join(f)
            }
        };
        let mut svc = BedrockInstanceService::new(tmp.path().join("store"), None).unwrap();
        let active = svc.active_instance().unwrap();
        let other = svc.create("Other", "").unwrap();
        let source = world(&live(WORLDS), "W", "Home");
        let rp = pack(&live("resource_packs").join("p"), "u", "[1,0,0]");
        let packs = vec![rp.to_string_lossy().into_owned()];

        assert!(copy_world_to_instance(&svc, &source, &other.id, &live, true).is_err());
        assert!(copy_world_to_instance(&svc, &source, &active.id, &live, false).is_err());
        assert!(copy_world_to_instance(&svc, tmp.path(), &other.id, &live, false).is_err());

        let copy = copy_world_to_instance(&svc, &source, &other.id, &live, false).unwrap();
        assert!(Path::new(&copy.path).starts_with(&other.directory));
        copy_packs_to_instance(&svc, &packs, &other.id, &live, false).unwrap();
        assert!(Path::new(&other.directory)
            .join("resource_packs/p/manifest.json")
            .is_file());

        // And back: from the stored instance into the live folder.
        let back =
            copy_world_to_instance(&svc, Path::new(&copy.path), &active.id, &live, false).unwrap();
        assert!(Path::new(&back.path).starts_with(live(WORLDS)));
        assert_eq!(back.name, "Home (copy)");
    }
}
