//! Installed versions of one game, under `<launcher>/games/<id>/`:
//! `versions/<folder>/` and `state.json`. The new version is complete before
//! the state points at it, so a stop in the middle leaves the old one.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::catalog::Game;
use crate::release::{safe_version, Release};
use crate::{saves, say, staging, write_json, zipsafe};

const MANIFEST: &str = "glacier-install.json";

#[derive(Debug, Clone)]
pub struct Paths {
    /// `<launcher>/games/<id>`
    pub root: PathBuf,
    pub data: PathBuf,
}

impl Paths {
    pub fn versions(&self) -> PathBuf {
        self.root.join("versions")
    }
    pub fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }
    fn state_file(&self) -> PathBuf {
        self.root.join("state.json")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    /// Folder names under `versions`.
    pub current: Option<String>,
    pub previous: Option<String>,
    pub release_index: Option<String>,
    pub last_exit: Option<LastExit>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastExit {
    pub code: Option<i32>,
    pub crashed: bool,
    pub no_mods: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ManifestFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Manifest {
    pub version: String,
    pub date: Option<String>,
    pub notes: Vec<String>,
    pub mod_api: Option<u32>,
    pub pack_format: Option<u32>,
    pub source: String,
    pub exe: String,
    pub files: Vec<ManifestFile>,
    pub has_info: bool,
}

/// What the window is told about a version.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub version: String,
    pub date: Option<String>,
    pub notes: Vec<String>,
    pub mod_api: Option<u32>,
    pub pack_format: Option<u32>,
    pub source: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct Installed {
    pub folder: String,
    pub dir: PathBuf,
    /// `None` when `glacier-install.json` is missing or damaged.
    pub manifest: Option<Manifest>,
}

impl Installed {
    pub fn exe(&self, game: &Game) -> PathBuf {
        self.dir.join(game.exe())
    }

    pub fn has_info(&self) -> bool {
        self.manifest.as_ref().is_some_and(|m| m.has_info)
    }

    pub fn info(&self) -> Version {
        match &self.manifest {
            Some(m) => Version {
                version: m.version.clone(),
                date: m.date.clone(),
                notes: m.notes.clone(),
                mod_api: m.mod_api,
                pack_format: m.pack_format,
                source: m.source.clone(),
                size_bytes: m.files.iter().map(|f| f.size).sum(),
            },
            None => Version {
                version: self.folder.clone(),
                date: None,
                notes: Vec::new(),
                mod_api: None,
                pack_format: None,
                source: "file".into(),
                size_bytes: crate::folder_size(&self.dir),
            },
        }
    }
}

fn read_manifest(dir: &Path) -> Option<Manifest> {
    let map = crate::read_object(&dir.join(MANIFEST)).ok()??;
    serde_json::from_value::<Manifest>(map.into())
        .ok()
        .filter(|m| !m.version.is_empty())
}

/// The version in `folder`, if that folder still holds the game.
pub fn installed(paths: &Paths, game: &Game, folder: Option<&str>) -> Option<Installed> {
    let folder = folder.filter(|f| safe_version(f))?;
    let dir = paths.versions().join(folder);
    let found = Installed {
        folder: folder.to_string(),
        manifest: read_manifest(&dir),
        dir,
    };
    (found.manifest.is_some() || found.exe(game).is_file()).then_some(found)
}

/// The state, and whether the file was damaged and had to be worked out again
/// from what is installed.
pub fn load_state(paths: &Paths) -> (State, bool) {
    let file = crate::read_object(&paths.state_file()).and_then(|map| match map {
        None => Ok(State::default()),
        Some(map) => serde_json::from_value(map.into()).map_err(|e| e.to_string()),
    });
    if let Ok(state) = file {
        return (state, false);
    }
    let mut found: Vec<(SystemTime, String)> = std::fs::read_dir(paths.versions())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let time = e.path().join(MANIFEST).metadata().ok()?.modified().ok()?;
            read_manifest(&e.path()).filter(|_| safe_version(&name))?;
            Some((time, name))
        })
        .collect();
    found.sort_by(|a, b| b.cmp(a));
    let mut names = found.into_iter().map(|(_, name)| name);
    let state = State {
        current: names.next(),
        previous: names.next(),
        ..State::default()
    };
    (state, true)
}

pub fn save_state(paths: &Paths, state: &State) -> Result<(), String> {
    let file = paths.state_file();
    if load_state(paths).1 {
        // Keeps the damaged file beside the new one.
        std::fs::copy(&file, paths.root.join("state.json.bak"))
            .map_err(|e| say("keep a copy of a damaged file", e))?;
    }
    write_json(&file, state)
}

pub fn hash(file: &Path) -> io::Result<(u64, String)> {
    let mut file = std::fs::File::open(file)?;
    let mut sha = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    let mut size = 0;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            let hex = sha.finalize().iter().map(|b| format!("{b:02x}")).collect();
            return Ok((size, hex));
        }
        sha.update(&buffer[..read]);
        size += read as u64;
    }
}

/// Whether the program knows `--info`. An older game would open its window
/// instead, so it is never tried on one. The names in the answer are looked
/// for: the compiler may turn the short `--info` itself into a number.
pub fn has_info_markers(bytes: &[u8]) -> bool {
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    has(b"mod_api") && has(b"pack_format")
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Info {
    pub version: Option<String>,
    pub mod_api: Option<u32>,
    pub pack_format: Option<u32>,
}

pub fn parse_info(output: &str) -> Option<Info> {
    let map = output.lines().find_map(crate::parse_object)?;
    let v = serde_json::Value::Object(map);
    Some(Info {
        version: v["version"]
            .as_str()
            .filter(|s| safe_version(s))
            .map(str::to_string),
        mod_api: crate::release::number(&v["mod_api"]),
        pack_format: crate::release::number(&v["pack_format"]),
    })
}

/// Runs `--info` without a window, for at most five seconds.
fn run_info(exe: &Path) -> Option<Info> {
    let mut command = Command::new(exe);
    command
        .arg("--info")
        .current_dir(exe.parent()?)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().ok()?;
    let stdout = child.stdout.take()?;
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = stdout.take(64 * 1024).read_to_end(&mut text);
        let _ = send.send(String::from_utf8_lossy(&text).into_owned());
    });
    let limit = Instant::now() + Duration::from_secs(5);
    while matches!(child.try_wait(), Ok(None)) && Instant::now() < limit {
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    parse_info(&receive.recv_timeout(Duration::from_secs(1)).ok()?)
}

/// Where the new files come from.
pub enum Source<'a> {
    /// A checked download.
    Release(&'a Path, &'a Release),
    /// A zip, or a folder holding the program.
    File(&'a Path),
}

/// Renames first, so a folder that is in use stays whole.
fn remove_dir(dir: &Path) -> bool {
    let aside = dir.with_file_name(format!(".trash-{}", uuid::Uuid::new_v4().simple()));
    if std::fs::rename(dir, &aside).is_err() {
        return !dir.exists();
    }
    // A leftover is cleared by the next install.
    let _ = std::fs::remove_dir_all(aside);
    true
}

/// Removes half-made installs, and with `keep` every other version.
fn prune(paths: &Paths, keep: Option<&State>) {
    // What an uninstall couldn't delete.
    for entry in std::fs::read_dir(&paths.root)
        .into_iter()
        .flatten()
        .flatten()
    {
        if entry.file_name().to_string_lossy().starts_with(".trash-") {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    let Ok(entries) = std::fs::read_dir(paths.versions()) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let old = keep.is_some_and(|s| {
            [&s.current, &s.previous]
                .iter()
                .all(|k| k.as_deref() != Some(name.as_str()))
        });
        if name.starts_with('.') {
            let _ = std::fs::remove_dir_all(entry.path());
        } else if old {
            remove_dir(&entry.path());
        }
    }
}

/// Unpacks or copies into `stage` so that the program is at its catalogue path.
fn lay_out(game: &Game, source: &Path, stage: &Path) -> Result<(), String> {
    let exe = game.exe();
    let (top, file) = exe.rsplit_once('/').unwrap_or(("", exe));
    let fill = |dest: &Path| {
        if source.is_dir() {
            zipsafe::copy_folder(source, dest, zipsafe::GAME)
        } else {
            zipsafe::unpack(source, dest, zipsafe::GAME)
        }
    };
    fill(stage)?;
    if stage.join(exe).is_file() {
        return Ok(());
    }
    // The player chose the game's own folder: it goes where the zip would put it.
    if !top.is_empty() && stage.join(file).is_file() {
        let aside = stage.with_extension("flat");
        std::fs::rename(stage, &aside).map_err(|e| say("unpack", e))?;
        let target = stage.join(top);
        std::fs::create_dir_all(target.parent().unwrap_or(stage)).map_err(|e| say("unpack", e))?;
        return std::fs::rename(&aside, target).map_err(|e| say("unpack", e));
    }
    Err(format!("The game's program ({file}) is not in there."))
}

/// Installs a new version beside the old one and switches to it. The old one
/// stays as the previous version.
pub fn install(paths: &Paths, game: &Game, source: Source) -> Result<(), String> {
    let (mut state, damaged) = load_state(paths);
    let versions = paths.versions();
    std::fs::create_dir_all(&versions).map_err(|e| say("make the game folder", e))?;
    prune(paths, None);
    let old = installed(paths, game, state.current.as_deref());
    if old.is_some() {
        saves::backup(paths, game, saves::Reason::BeforeUpdate)?;
    }

    let stage = staging(&versions);
    let result = stage_and_switch(paths, game, source, &stage);
    let (folder, version) = match result {
        Ok(done) => done,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&stage);
            let _ = std::fs::remove_dir_all(stage.with_extension("flat"));
            return Err(e);
        }
    };
    // Installing the same version again keeps the older one to go back to.
    if let Some(old) = old {
        if old.info().version != version {
            state.previous = Some(old.folder);
        }
    }
    state.current = Some(folder);
    state.last_exit = None;
    save_state(paths, &state)?;
    prune(paths, (!damaged).then_some(&state));
    Ok(())
}

fn stage_and_switch(
    paths: &Paths,
    game: &Game,
    source: Source,
    stage: &Path,
) -> Result<(String, String), String> {
    let (from, release) = match source {
        Source::Release(zip, release) => (zip, Some(release)),
        Source::File(path) => (path, None),
    };
    lay_out(game, from, stage)?;
    let exe = stage.join(game.exe());
    let bytes = std::fs::read(&exe).map_err(|e| say("read the game's program", e))?;
    let has_info = has_info_markers(&bytes);
    let info = has_info
        .then(|| run_info(&exe))
        .flatten()
        .unwrap_or_default();

    let mut files = Vec::new();
    for (path, _) in zipsafe::walk(stage)? {
        let (size, sha256) = hash(&stage.join(&path)).map_err(|e| say("check the files", e))?;
        files.push(ManifestFile { path, size, sha256 });
    }
    let manifest = Manifest {
        version: match release {
            Some(r) => r.version.clone(),
            // A file says nothing about itself, so its program names it.
            None => info.version.unwrap_or_else(|| {
                let sha: String = Sha256::digest(&bytes)
                    .iter()
                    .take(4)
                    .map(|b| format!("{b:02x}"))
                    .collect();
                format!("local-{sha}")
            }),
        },
        date: release.and_then(|r| r.date.clone()),
        notes: release.map(|r| r.notes.clone()).unwrap_or_default(),
        mod_api: info
            .mod_api
            .or(release.filter(|_| has_info).and_then(|r| r.mod_api)),
        pack_format: info
            .pack_format
            .or(release.filter(|_| has_info).and_then(|r| r.pack_format)),
        source: if release.is_some() {
            "download"
        } else {
            "file"
        }
        .into(),
        exe: game.exe().into(),
        files,
        has_info,
    };
    write_json(&stage.join(MANIFEST), &manifest)?;

    let versions = paths.versions();
    let mut folder = manifest.version.clone();
    let mut n = 1;
    while versions.join(&folder).exists() {
        n += 1;
        folder = format!("{}~{n}", manifest.version);
    }
    std::fs::rename(stage, versions.join(&folder)).map_err(|e| say("finish the install", e))?;
    Ok((folder, manifest.version))
}

pub fn rollback(paths: &Paths, game: &Game) -> Result<(), String> {
    let (mut state, _) = load_state(paths);
    let previous = installed(paths, game, state.previous.as_deref())
        .filter(|p| p.exe(game).is_file())
        .ok_or("There is no earlier version to go back to.")?;
    saves::backup(paths, game, saves::Reason::BeforeUpdate)?;
    state.previous = state.current.replace(previous.folder);
    state.last_exit = None;
    save_state(paths, &state)
}

/// Removes the game itself. Saves, backups, packs and mods stay.
pub fn uninstall(paths: &Paths) -> Result<(), String> {
    let (mut state, _) = load_state(paths);
    let versions = paths.versions();
    if versions.exists() && !remove_dir(&versions) {
        return Err("Couldn't remove the game: close it and anything using its folder.".into());
    }
    state.current = None;
    state.previous = None;
    state.last_exit = None;
    save_state(paths, &state)
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repair {
    pub checked: usize,
    pub damaged: Vec<String>,
    pub fixed: Vec<String>,
    pub needs_file: bool,
}

/// Compares every installed file with what was installed.
pub fn check(version: &Installed) -> Repair {
    let Some(manifest) = &version.manifest else {
        return Repair {
            needs_file: true,
            ..Repair::default()
        };
    };
    let damaged: Vec<String> = manifest
        .files
        .iter()
        .filter(|f| {
            zipsafe::clean_name(&f.path).is_err()
                || hash(&version.dir.join(&f.path))
                    .map_or(true, |(size, sha)| size != f.size || sha != f.sha256)
        })
        .map(|f| f.path.clone())
        .collect();
    Repair {
        checked: manifest.files.len(),
        needs_file: !damaged.is_empty(),
        damaged,
        fixed: Vec::new(),
    }
}

/// Replaces damaged files from the zip of the same version. Only a file that
/// matches what was installed is used.
pub fn repair_from(
    paths: &Paths,
    game: &Game,
    version: &Installed,
    zip: &Path,
) -> Result<Repair, String> {
    let mut report = check(version);
    let Some(manifest) = &version.manifest else {
        return Ok(report);
    };
    if report.damaged.is_empty() {
        return Ok(report);
    }
    let stage = staging(&paths.versions());
    let result = lay_out(game, zip, &stage).map(|_| {
        for name in &report.damaged {
            let Some(wanted) = manifest.files.iter().find(|f| &f.path == name) else {
                continue;
            };
            let from = stage.join(name);
            if zipsafe::clean_name(name).is_err()
                || !hash(&from).is_ok_and(|(_, sha)| sha == wanted.sha256)
            {
                continue;
            }
            let to = version.dir.join(name);
            let moved = to
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|_| std::fs::rename(&from, &to));
            if moved.is_ok() {
                report.fixed.push(name.clone());
            }
        }
    });
    let _ = std::fs::remove_dir_all(&stage);
    result?;
    report.needs_file = report.fixed.len() < report.damaged.len();
    Ok(report)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::testing::{write, zip};

    pub(crate) fn setup() -> (tempfile::TempDir, Paths, &'static Game) {
        let t = tempfile::tempdir().unwrap();
        let paths = Paths {
            root: t.path().join("games/g"),
            data: t.path().join("data"),
        };
        (t, paths, &crate::catalog::builtin()[0])
    }

    fn package(t: &Path, game: &Game, program: &str, version: &str) -> (PathBuf, Release) {
        let path = t.join(format!("{version}.zip"));
        zip(
            &path,
            &[
                (game.exe(), program.as_bytes()),
                ("LostInTheForest/data.txt", b"data"),
            ],
        );
        let (size, sha256) = hash(&path).unwrap();
        let release = Release {
            version: version.into(),
            date: None,
            notes: vec!["new".into()],
            mod_api: Some(1),
            pack_format: Some(1),
            name: "g.zip".into(),
            size,
            sha256,
        };
        (path, release)
    }

    fn put(paths: &Paths, game: &Game, t: &Path, version: &str) {
        let (zip, release) = package(t, game, version, version);
        install(paths, game, Source::Release(&zip, &release)).unwrap();
    }

    fn current(paths: &Paths, game: &Game) -> Installed {
        installed(paths, game, load_state(paths).0.current.as_deref()).unwrap()
    }

    fn folders(paths: &Paths) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(paths.versions())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn install_update_and_rollback_keep_one_previous() {
        let (t, paths, game) = setup();
        put(&paths, game, t.path(), "1.0");
        let v = current(&paths, game).info();
        assert_eq!((v.version.as_str(), v.source.as_str()), ("1.0", "download"));
        // The program has no `--info`, so what the release says doesn't count.
        assert_eq!((v.mod_api, v.pack_format), (None, None));
        assert!(rollback(&paths, game).is_err());

        write(&paths.data.join("save.txt"), "run");
        put(&paths, game, t.path(), "1.1");
        put(&paths, game, t.path(), "1.2");
        assert_eq!(folders(&paths), ["1.1", "1.2"]);
        assert_eq!(std::fs::read_dir(paths.backups()).unwrap().count(), 2);

        put(&paths, game, t.path(), "1.2");
        assert_eq!(folders(&paths), ["1.1", "1.2~2"]);
        rollback(&paths, game).unwrap();
        assert_eq!(current(&paths, game).info().version, "1.1");
        rollback(&paths, game).unwrap();
        assert_eq!(current(&paths, game).info().version, "1.2");

        uninstall(&paths).unwrap();
        assert!(!paths.versions().exists() && paths.data.join("save.txt").exists());
    }

    #[test]
    fn a_failed_or_interrupted_install_leaves_the_old_version() {
        let (t, paths, game) = setup();
        put(&paths, game, t.path(), "1.0");
        let bad = t.path().join("bad.zip");
        zip(&bad, &[("LostInTheForest/readme.txt", b"no program")]);
        let err = install(&paths, game, Source::File(&bad)).unwrap_err();
        assert!(err.contains("not in there"), "{err}");
        assert_eq!(folders(&paths), ["1.0"]);

        // A stop in the middle of unpacking.
        write(&paths.versions().join(".staging-dead/half"), "x");
        assert_eq!(current(&paths, game).info().version, "1.0");
        put(&paths, game, t.path(), "1.1");
        assert_eq!(folders(&paths), ["1.0", "1.1"]);
    }

    #[test]
    fn a_local_file_or_flat_folder_gets_a_version_from_its_program() {
        let (t, paths, game) = setup();
        let name = game.exe().rsplit('/').next().unwrap();
        write(&t.path().join("flat").join(name), "program");
        install(&paths, game, Source::File(&t.path().join("flat"))).unwrap();
        let v = current(&paths, game);
        assert!(v.info().version.starts_with("local-") && v.exe(game).is_file());
        assert_eq!(v.info().source, "file");
    }

    #[test]
    fn damaged_files_are_found_and_repaired() {
        let (t, paths, game) = setup();
        put(&paths, game, t.path(), "1.0");
        let v = current(&paths, game);
        assert!(check(&v).damaged.is_empty() && check(&v).checked == 2);
        write(&v.dir.join("LostInTheForest/data.txt"), "DATA");
        std::fs::remove_file(v.exe(game)).unwrap();
        assert_eq!(check(&v).damaged.len(), 2);

        let (other, _) = package(t.path(), game, "other program", "9.9");
        let r = repair_from(&paths, game, &v, &other).unwrap();
        assert_eq!((r.fixed.len(), r.needs_file), (1, true));
        let (same, _) = package(t.path(), game, "1.0", "1.0");
        let r = repair_from(&paths, game, &v, &same).unwrap();
        assert_eq!((r.fixed.len(), r.needs_file), (1, false));
        assert!(check(&v).damaged.is_empty());
        assert_eq!(folders(&paths), ["1.0"]);
    }

    #[test]
    fn damaged_older_newer_and_empty_state_and_manifest_files() {
        let (t, paths, game) = setup();
        put(&paths, game, t.path(), "1.0");
        std::thread::sleep(Duration::from_millis(20));
        put(&paths, game, t.path(), "1.1");
        for bad in ["{", "", "[1]", r#"{"current":5}"#] {
            write(&paths.state_file(), bad);
            let (state, damaged) = load_state(&paths);
            assert!(damaged, "{bad:?}");
            assert_eq!(state.current.as_deref(), Some("1.1"));
            assert_eq!(state.previous.as_deref(), Some("1.0"));
        }
        // Nothing is thrown away while the state is damaged.
        write(&paths.versions().join("0.9").join(game.exe()), "old");
        put(&paths, game, t.path(), "1.2");
        assert_eq!(folders(&paths), ["0.9", "1.0", "1.1", "1.2"]);
        assert!(paths.root.join("state.json.bak").exists());

        write(&paths.state_file(), r#"{"current":"1.0","later":1}"#);
        assert_eq!(
            load_state(&paths),
            (
                State {
                    current: Some("1.0".into()),
                    ..State::default()
                },
                false
            )
        );
        write(&paths.state_file(), r#"{"current":"../../x"}"#);
        assert!(installed(&paths, game, load_state(&paths).0.current.as_deref()).is_none());

        let dir = paths.versions().join("1.1");
        for bad in ["{", "", "{}"] {
            write(&dir.join(MANIFEST), bad);
            let v = installed(&paths, game, Some("1.1")).unwrap();
            assert_eq!(v.info().version, "1.1");
            assert!(check(&v).needs_file);
        }
        write(&dir.join(MANIFEST), r#"{"version":"2","later":true}"#);
        assert_eq!(
            installed(&paths, game, Some("1.1")).unwrap().info().version,
            "2"
        );
    }

    #[test]
    fn info_is_only_asked_of_a_program_that_knows_it() {
        assert!(!has_info_markers(b""));
        assert!(!has_info_markers(b"MZ pack_format only"));
        assert!(!has_info_markers(b"mod_api only"));
        assert!(has_info_markers(b"..mod_api..pack_format.."));
        let info = parse_info("noise\n{\"version\":\"0.7\",\"mod_api\":1}\n").unwrap();
        assert_eq!(
            (info.version.as_deref(), info.mod_api, info.pack_format),
            (Some("0.7"), Some(1), None)
        );
        assert_eq!(parse_info("usage: game"), None);
    }
}
