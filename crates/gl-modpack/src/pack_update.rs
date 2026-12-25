//! Updating an instance that was installed from a modpack. No network here:
//! the caller puts every new file into a staging folder first, then [`plan`]
//! decides what may change and [`apply`] changes it, all or nothing.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use crate::error::{ModpackError, Result};
use crate::hash::sha1_hex_file;
use crate::manifest::is_plain_relative;

/// Inside the instance, so moving a staged file into place never crosses drives.
pub const WORK_DIR: &str = ".glacier-update";
/// Where files the player had changed go when the pack replaces them.
pub const SAVED_DIR: &str = "replaced-by-pack-update";
/// The pack's record in the instance folder. A pack may not ship it.
pub const SOURCE_FILE: &str = ".glacier-pack.json";

/// Files the player sets up for themselves; a changed one is never replaced.
const PERSONAL: [&str; 3] = ["options.txt", "optionsof.txt", "servers.dat"];

/// One file a pack version put into the instance.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PackFile {
    /// Relative to the instance, with forward slashes.
    pub path: String,
    #[serde(default)]
    pub sha1: String,
    /// Only used when no SHA-1 is known.
    #[serde(default)]
    pub size: u64,
    /// The mod's project on the site, to recognise it under a new file name.
    #[serde(default)]
    pub project: String,
    /// The exact file on the site, so an unchanged one isn't asked for again.
    #[serde(default)]
    pub file_ref: String,
}

impl PackFile {
    /// True when `disk` still holds exactly what the pack put there.
    pub fn matches(&self, disk: &Path) -> bool {
        if !self.sha1.is_empty() {
            return sha1_hex_file(disk).is_ok_and(|h| h.eq_ignore_ascii_case(&self.sha1));
        }
        self.size > 0 && fs::metadata(disk).is_ok_and(|m| m.is_file() && m.len() == self.size)
    }

    /// The file as it lies in the instance now, switched off or not.
    pub fn on_disk(&self, root: &Path) -> Option<PathBuf> {
        let plain = root.join(&self.path);
        if plain.is_file() {
            return Some(plain);
        }
        let off = root.join(disabled_name(&self.path)?);
        off.is_file().then_some(off)
    }
}

/// Windows names ignore case, so two spellings are one file.
fn key(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

fn disabled_name(path: &str) -> Option<String> {
    let k = key(path);
    (k.starts_with("mods/") && k.ends_with(".jar")).then(|| format!("{path}.disabled"))
}

/// Refuses a pack path that leaves the instance or touches the launcher's own files.
pub fn check_path(path: &str) -> Result<()> {
    let k = key(path);
    let top = k.split('/').next().unwrap_or_default();
    if !is_plain_relative(Path::new(path)) || [WORK_DIR, SAVED_DIR, SOURCE_FILE].contains(&top) {
        return Err(ModpackError::UnsafePath(path.to_string()));
    }
    Ok(())
}

/// False when every Minecraft version a pack build names is older than the
/// instance's: its worlds can't go back. Names that aren't plain version
/// numbers ("Fabric", snapshots) say nothing.
pub fn not_older(game_versions: &[String], current: &str) -> bool {
    let number = |v: &str| {
        v.split('.')
            .map(|part| part.parse::<u32>().ok())
            .collect::<Option<Vec<_>>>()
    };
    let named: Vec<Vec<u32>> = game_versions.iter().filter_map(|v| number(v)).collect();
    match number(current) {
        Some(current) if !named.is_empty() => named.iter().any(|v| *v >= current),
        _ => true,
    }
}

/// Which of the newer builds (newest first, each with its loaders) to offer.
/// A pack may publish one build per loader, so an update never changes the
/// loader. With the installed loader unknown, the newest build is offered.
pub fn pick_build(offered: &[&[String]], ours: &[String]) -> Option<usize> {
    offered.iter().position(|loaders| {
        ours.is_empty() || loaders.is_empty() || loaders.iter().any(|l| ours.contains(l))
    })
}

/// Lists the pack's `overrides/` and `client-overrides/` files and, with
/// `dest`, writes them there. One unsafe path refuses the whole pack.
pub fn read_overrides(zip_path: &Path, dest: Option<&Path>) -> Result<Vec<PackFile>> {
    let mut archive = zip::ZipArchive::new(fs::File::open(zip_path)?)?;
    let mut files = BTreeMap::new();
    // The client folder is read last, so it wins.
    for prefix in ["overrides/", "client-overrides/"] {
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            let name = entry.name()?.replace('\\', "/");
            let Some(rel) = name.strip_prefix(prefix) else {
                continue;
            };
            if rel.is_empty() || entry.is_dir() {
                continue;
            }
            check_path(rel)?;
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            if let Some(dest) = dest {
                let target = dest.join(rel);
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(target, &bytes)?;
            }
            files.insert(
                key(rel),
                PackFile {
                    path: rel.to_string(),
                    sha1: hex(&Sha1::digest(&bytes)),
                    size: bytes.len() as u64,
                    ..Default::default()
                },
            );
        }
    }
    Ok(files.into_values().collect())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// One change to the instance. Paths are relative to it.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// Move `staged` to `to`. `keep` saves a copy of what was at `to`.
    Put {
        staged: String,
        to: String,
        keep: bool,
    },
    Remove {
        path: String,
    },
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| gl_persistence::is_link(&m))
}

/// Writing through a linked folder would change other instances too.
fn check_no_link(root: &Path, rel: &str) -> Result<()> {
    let mut at = root.to_path_buf();
    for part in Path::new(rel).components() {
        at.push(part);
        if is_link(&at) {
            let shown = at.strip_prefix(root).unwrap_or(&at).display();
            return Err(ModpackError::Other(format!(
                "\"{shown}\" in this instance is a shared (linked) folder or file. Remove it from its sync pack first."
            )));
        }
    }
    Ok(())
}

/// Decides what moving from the `old` pack files to the `new` ones changes.
/// Files the player added are never touched, a file the new pack dropped goes
/// only if it is unchanged, and existing worlds stay as they are.
pub fn plan(root: &Path, old: &[PackFile], new: &[PackFile]) -> Result<Vec<Change>> {
    let by_path: HashMap<String, &PackFile> = old.iter().map(|f| (key(&f.path), f)).collect();
    let new_keys: BTreeMap<String, &PackFile> = new.iter().map(|f| (key(&f.path), f)).collect();
    // Mods the player switched off, by project, to keep a newer file off too.
    let switched_off: Vec<&str> = old
        .iter()
        .filter(|f| !f.project.is_empty())
        .filter(|f| {
            !root.join(&f.path).is_file()
                && disabled_name(&f.path).is_some_and(|d| root.join(d).is_file())
        })
        .map(|f| f.project.as_str())
        .collect();

    let mut changes = Vec::new();
    for (k, file) in &new_keys {
        check_path(&file.path)?;
        let parts: Vec<&str> = file.path.split(['/', '\\']).collect();
        if k.starts_with("saves/") && parts.len() > 2 && root.join("saves").join(parts[1]).exists()
        {
            continue;
        }
        let mut to = file.path.clone();
        if let Some(off) = disabled_name(&file.path) {
            let was_off = !root.join(&file.path).exists()
                && (root.join(&off).is_file() || switched_off.contains(&file.project.as_str()));
            if was_off {
                to = off;
            }
        }
        let target = root.join(&to);
        if target.is_dir() {
            return Err(ModpackError::Other(format!(
                "\"{to}\" is a folder here but a file in the pack."
            )));
        }
        let exists = target.is_file();
        if exists && file.matches(&target) {
            continue;
        }
        let untouched = exists && by_path.get(k).is_some_and(|o| o.matches(&target));
        if exists && !untouched && PERSONAL.contains(&k.as_str()) {
            continue;
        }
        check_no_link(root, &to)?;
        changes.push(Change::Put {
            staged: file.path.clone(),
            to,
            keep: exists && !untouched,
        });
    }

    for file in old {
        let k = key(&file.path);
        if new_keys.contains_key(&k) || k.starts_with("saves/") || check_path(&file.path).is_err() {
            continue;
        }
        let Some(disk) = file.on_disk(root) else {
            continue;
        };
        if !file.matches(&disk) {
            continue;
        }
        let path = if disk == root.join(&file.path) {
            file.path.clone()
        } else {
            format!("{}.disabled", file.path)
        };
        check_no_link(root, &path)?;
        changes.push(Change::Remove { path });
    }
    Ok(changes)
}

/// An empty work folder. Leftovers of an update that was cut off may hold
/// original files, so they go to the Recycle Bin.
pub fn prepare_work_dir(root: &Path) -> Result<PathBuf> {
    let work = root.join(WORK_DIR);
    if fs::symlink_metadata(&work).is_ok() {
        if is_link(&work) {
            return Err(ModpackError::Other(format!(
                "\"{WORK_DIR}\" is a link. Delete it and try again."
            )));
        }
        if work.join("old").exists() {
            gl_persistence::recycle(&work)?;
        } else {
            fs::remove_dir_all(&work)?;
        }
    }
    fs::create_dir_all(&work)?;
    Ok(work)
}

fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(from, to)
}

/// Makes the planned changes. `staged` holds the new files. On any error
/// everything already moved goes back, and the instance is as it was.
/// Returns how many of the player's own versions were saved under
/// `replaced-by-pack-update/<stamp>/`.
pub fn apply(
    root: &Path,
    work: &Path,
    staged: &Path,
    changes: &[Change],
    stamp: &str,
) -> Result<usize> {
    let old = work.join("old");
    // (where it is now, where it came from)
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut kept: Vec<String> = Vec::new();
    let result = (|| -> Result<()> {
        for change in changes {
            let (to, from_staged, keep) = match change {
                Change::Put {
                    staged: s,
                    to,
                    keep,
                } => (to, Some(staged.join(s)), *keep),
                Change::Remove { path } => (path, None, false),
            };
            let target = root.join(to);
            let cant =
                |e: std::io::Error| ModpackError::Other(format!("Couldn't change \"{to}\": {e}"));
            if target.is_file() {
                let aside = old.join(to);
                move_file(&target, &aside).map_err(cant)?;
                moved.push((aside, target.clone()));
                if keep {
                    kept.push(to.clone());
                }
            }
            if let Some(from) = from_staged {
                move_file(&from, &target).map_err(cant)?;
                moved.push((target, from));
            }
        }
        for rel in &kept {
            let saved = root.join(SAVED_DIR).join(stamp).join(rel);
            let aside = old.join(rel);
            move_file(&aside, &saved)?;
            moved.push((saved, aside));
        }
        Ok(())
    })();
    if let Err(e) = result {
        for (now, before) in moved.iter().rev() {
            if let Err(back) = move_file(now, before) {
                return Err(ModpackError::Other(format!(
                    "{e}. Putting {} back also failed ({back}); the file is at {}.",
                    before.display(),
                    now.display()
                )));
            }
        }
        return Err(e);
    }
    Ok(kept.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn put(root: &Path, rel: &str, body: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    fn read(root: &Path, rel: &str) -> String {
        fs::read_to_string(root.join(rel)).unwrap_or_default()
    }

    fn file(path: &str, body: &str) -> PackFile {
        PackFile {
            path: path.into(),
            sha1: hex(&Sha1::digest(body.as_bytes())),
            size: body.len() as u64,
            ..Default::default()
        }
    }

    /// Stages `new` and runs the whole update.
    fn update(root: &Path, old: &[PackFile], new: &[(&str, &str)]) -> usize {
        let work = prepare_work_dir(root).unwrap();
        let staged = work.join("new");
        let files: Vec<PackFile> = new
            .iter()
            .map(|(path, body)| {
                put(&staged, path, body);
                file(path, body)
            })
            .collect();
        let changes = plan(root, old, &files).unwrap();
        apply(root, &work, &staged, &changes, "1").unwrap()
    }

    #[test]
    fn replaces_pack_files_and_leaves_the_players_own() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "mods/a-1.jar", "a1");
        put(root, "mods/mine.jar", "mine");
        put(root, "mods/edited.jar", "my patch");
        put(root, "config/a.toml", "x = 9");
        let old = [
            file("mods/a-1.jar", "a1"),
            file("mods/edited.jar", "e1"),
            file("config/a.toml", "x = 1"),
        ];
        let saved = update(
            root,
            &old,
            &[("mods/a-2.jar", "a2"), ("config/a.toml", "x = 2")],
        );
        assert!(
            !root.join("mods/a-1.jar").exists(),
            "unchanged old file goes"
        );
        assert_eq!(read(root, "mods/a-2.jar"), "a2");
        assert_eq!(read(root, "mods/mine.jar"), "mine");
        assert_eq!(read(root, "mods/edited.jar"), "my patch");
        assert_eq!(read(root, "config/a.toml"), "x = 2");
        assert_eq!(saved, 1);
        assert_eq!(
            read(root, "replaced-by-pack-update/1/config/a.toml"),
            "x = 9"
        );
    }

    #[test]
    fn a_users_file_with_the_same_name_is_saved_not_destroyed() {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "mods/b.jar", "mine");
        assert_eq!(update(dir.path(), &[], &[("mods/b.jar", "pack")]), 1);
        assert_eq!(
            read(dir.path(), "replaced-by-pack-update/1/mods/b.jar"),
            "mine"
        );
    }

    #[test]
    fn switched_off_mods_stay_off() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "mods/same.jar.disabled", "s1");
        put(root, "mods/renamed-1.jar.disabled", "r1");
        put(root, "mods/gone.jar.disabled", "g1");
        let mut old = [
            file("mods/same.jar", "s1"),
            file("mods/renamed-1.jar", "r1"),
            file("mods/gone.jar", "g1"),
        ];
        old[1].project = "r".into();
        let work = prepare_work_dir(root).unwrap();
        let staged = work.join("new");
        put(&staged, "mods/same.jar", "s2");
        put(&staged, "mods/renamed-2.jar", "r2");
        let mut renamed = file("mods/renamed-2.jar", "r2");
        renamed.project = "r".into();
        let changes = plan(root, &old, &[file("mods/same.jar", "s2"), renamed]).unwrap();
        apply(root, &work, &staged, &changes, "1").unwrap();
        assert_eq!(read(root, "mods/same.jar.disabled"), "s2");
        assert_eq!(read(root, "mods/renamed-2.jar.disabled"), "r2");
        assert!(!root.join("mods/same.jar").exists());
        assert!(!root.join("mods/renamed-1.jar.disabled").exists());
        assert!(!root.join("mods/gone.jar.disabled").exists());
    }

    #[test]
    fn a_change_of_case_only_keeps_the_new_file() {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "mods/sodium.jar", "s1");
        update(
            dir.path(),
            &[file("mods/sodium.jar", "s1")],
            &[("mods/Sodium.jar", "s2")],
        );
        assert_eq!(read(dir.path(), "mods/Sodium.jar"), "s2");
    }

    #[test]
    fn existing_worlds_and_changed_personal_files_stay() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "saves/Map/level.dat", "played");
        put(root, "options.txt", "my keys");
        update(
            root,
            &[
                file("saves/Map/level.dat", "fresh"),
                file("saves/Map/old.dat", "o"),
                file("options.txt", "pack keys"),
            ],
            &[
                ("saves/Map/level.dat", "fresh 2"),
                ("saves/New/level.dat", "n"),
                ("options.txt", "pack keys 2"),
            ],
        );
        assert_eq!(read(root, "saves/Map/level.dat"), "played");
        assert_eq!(read(root, "saves/New/level.dat"), "n");
        assert_eq!(read(root, "options.txt"), "my keys");
    }

    #[test]
    fn a_failed_change_puts_everything_back() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "mods/a.jar", "a1");
        put(root, "mods/drop.jar", "d");
        put(root, "config/c.toml", "mine");
        let work = prepare_work_dir(root).unwrap();
        let staged = work.join("new");
        put(&staged, "mods/a.jar", "a2");
        put(&staged, "config/c.toml", "c2");
        let changes = [
            Change::Put {
                staged: "config/c.toml".into(),
                to: "config/c.toml".into(),
                keep: true,
            },
            Change::Remove {
                path: "mods/drop.jar".into(),
            },
            Change::Put {
                staged: "mods/a.jar".into(),
                to: "mods/a.jar".into(),
                keep: false,
            },
            // Nothing was staged for this one.
            Change::Put {
                staged: "mods/missing.jar".into(),
                to: "mods/missing.jar".into(),
                keep: false,
            },
        ];
        assert!(apply(root, &work, &staged, &changes, "1").is_err());
        assert_eq!(read(root, "mods/a.jar"), "a1");
        assert_eq!(read(root, "mods/drop.jar"), "d");
        assert_eq!(read(root, "config/c.toml"), "mine");
        assert!(!root.join("mods/missing.jar").exists());
    }

    #[test]
    fn a_build_for_an_older_minecraft_is_not_an_update() {
        let v = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(!not_older(&v(&["1.20.1", "Fabric"]), "1.21.1"));
        assert!(not_older(&v(&["1.21.10"]), "1.21.9"));
        assert!(not_older(&v(&["1.21.1"]), "1.21.1"));
        assert!(not_older(&v(&["Fabric"]), "1.21.1"));
        assert!(not_older(&v(&["1.20.1"]), "24w14a"));
    }

    #[test]
    fn an_update_stays_on_the_installed_loader() {
        let fabric = vec!["fabric".to_string()];
        let forge = vec!["forge".to_string()];
        let offered: [&[String]; 2] = [&fabric, &forge];
        assert_eq!(pick_build(&offered, &forge), Some(1));
        assert_eq!(pick_build(&offered[..1], &forge), None);
        assert_eq!(pick_build(&offered, &[]), Some(0));
    }

    #[test]
    fn unsafe_paths_refuse_the_pack() {
        let dir = tempfile::tempdir().unwrap();
        for bad in [
            "../x",
            "C:/x",
            "mods/../../x",
            ".glacier-pack.json",
            ".Glacier-Update/a",
        ] {
            assert!(check_path(bad).is_err(), "{bad}");
            assert!(plan(dir.path(), &[], &[file(bad, "x")]).is_err(), "{bad}");
        }
        let pack = dir.path().join("p.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&pack).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("overrides/../../escape.txt", opts).unwrap();
        zip.write_all(b"no").unwrap();
        zip.finish().unwrap();
        assert!(read_overrides(&pack, Some(&dir.path().join("out"))).is_err());
    }

    #[test]
    fn overrides_are_listed_with_the_client_folder_winning() {
        let dir = tempfile::tempdir().unwrap();
        let pack = dir.path().join("p.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&pack).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        for (name, body) in [
            ("client-overrides/a.txt", "client"),
            ("overrides/a.txt", "both"),
        ] {
            zip.start_file(name, opts).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let out = dir.path().join("out");
        let files = read_overrides(&pack, Some(&out)).unwrap();
        assert_eq!(files, vec![file("a.txt", "client")]);
        assert_eq!(read(&out, "a.txt"), "client");
    }

    #[cfg(windows)]
    #[test]
    fn a_linked_folder_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("instance");
        let shared = dir.path().join("shared");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&shared).unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(root.join("config"))
            .arg(&shared)
            .output()
            .unwrap();
        assert!(made.status.success());
        assert!(plan(&root, &[], &[file("config/a.toml", "x")]).is_err());
        fs::remove_dir(root.join("config")).unwrap();
    }
}
