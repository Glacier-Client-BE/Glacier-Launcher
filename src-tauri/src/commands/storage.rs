//! The Storage section of Settings: what Glacier keeps on disk, what can be
//! cleared because it comes back by itself, and the largest items.
//!
//! `snapshot` reads the live state, `plan` decides (what is used, removable or
//! unused) and `scan` adds up the sizes. Clean and remove work all of it out
//! again, so no path ever comes from the window.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use gl_clients::horizon as hz;
use serde::Serialize;
use tauri::State;

use crate::state::AppState;

/// Downloads younger than this may still be unpacking or installing.
const DOWNLOAD_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const LOG_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const SCAN_THREADS: usize = 3;
const LARGEST: usize = 8;

const SAFE_DOWNLOADS: &str = "downloads";
const SAFE_CACHE: &str = "cache";
const SAFE_JAVA: &str = "java";
const SAFE_LOGS: &str = "logs";
const SAFE_IDS: [&str; 4] = [SAFE_DOWNLOADS, SAFE_CACHE, SAFE_JAVA, SAFE_LOGS];

#[derive(Debug, Serialize)]
pub struct StorageGroup {
    id: &'static str,
    label: &'static str,
    bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct StorageSafe {
    id: &'static str,
    label: &'static str,
    detail: String,
    bytes: u64,
    default_on: bool,
}

#[derive(Debug, Serialize)]
pub struct StorageItem {
    id: String,
    label: String,
    detail: String,
    bytes: u64,
    action: &'static str,
    path: String,
}

#[derive(Debug, Serialize)]
pub struct StorageOverview {
    total_bytes: u64,
    free_bytes: u64,
    drive: String,
    groups: Vec<StorageGroup>,
    safe: Vec<StorageSafe>,
    largest: Vec<StorageItem>,
}

#[derive(Debug, Serialize)]
pub struct CleanResult {
    freed_bytes: u64,
    failed: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct RemoveResult {
    freed_bytes: u64,
}

// ---------------------------------------------------------------------------
// Snapshot: plain data read from the app
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct Instance {
    id: String,
    name: String,
    dir: PathBuf,
    loader_profile: String,
    version: String,
    java_path: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct Settings {
    java_path: String,
    default_version: String,
    active_bedrock: String,
}

#[derive(Debug, Clone, Copy, Default)]
struct Running {
    java: bool,
    horizon: bool,
    bedrock: bool,
}

#[derive(Debug, Clone)]
struct Snapshot {
    root: PathBuf,
    java: PathBuf,
    runtime_roots: Vec<PathBuf>,
    horizon: PathBuf,
    /// `%APPDATA%`, where the Horizon launcher keeps its builds.
    appdata: Option<PathBuf>,
    official_choice: Option<String>,
    instances: Vec<Instance>,
    /// `None` when the settings can't be read: defaults would make used
    /// things look unused.
    settings: Option<Settings>,
    registered_bedrock: Vec<PathBuf>,
    running: Running,
    /// Files that belong to unfinished downloads; `None` when that can't be told.
    protected: Option<HashSet<String>>,
    now: SystemTime,
}

/// Horizon and our own games share the process list but not Java's files.
fn is_java(process: &str) -> bool {
    process != hz::PROCESS_KEY && !process.starts_with("game:")
}

fn running_now(state: &AppState) -> Running {
    let processes = state.java_processes.list();
    Running {
        java: processes.iter().any(|p| is_java(&p.instance_id)),
        horizon: processes.iter().any(|p| p.instance_id == hz::PROCESS_KEY),
        bedrock: gl_launch::bedrock::find_game_process().is_some(),
    }
}

/// `gl_settings::load` answers with defaults when the file and its copy are
/// unreadable; what it moved aside shows that the player had settings.
fn settings_were_lost(root: &Path) -> bool {
    !root.join("settings.json").exists()
        && ["settings.json.corrupt", "settings.json.bak"]
            .iter()
            .any(|name| root.join(name).exists())
}

fn snapshot(state: &AppState) -> Result<Snapshot, String> {
    let root = gl_settings::launcher_root();
    let (instances, java) = {
        let svc = state
            .java_instances
            .lock()
            .map_err(|_| "java instance service lock poisoned".to_string())?;
        let instances = svc
            .instances()
            .into_iter()
            .map(|i| Instance {
                dir: PathBuf::from(&i.directory),
                id: i.id,
                name: i.name,
                loader_profile: i.loader_profile_id.unwrap_or_default(),
                version: i.version_id,
                java_path: i.settings.java_path,
            })
            .collect();
        (instances, svc.root_dir().to_path_buf())
    };

    let runtime_roots = super::launch::runtime_roots(&java);

    let settings = gl_settings::load()
        .ok()
        .filter(|_| !settings_were_lost(&root))
        .map(|s| Settings {
            java_path: s.java_runtime_path,
            default_version: s.java_active_version,
            active_bedrock: s.active_vanilla_version,
        });
    let registered_bedrock = [
        gl_launch::bedrock::RELEASE_FAMILY_NAME,
        gl_launch::bedrock::PREVIEW_FAMILY_NAME,
    ]
    .into_iter()
    .filter_map(gl_launch::bedrock::find_package)
    .map(|p| p.path)
    .collect();

    let live: Vec<String> = state
        .downloads
        .active_entries()
        .into_iter()
        .filter(|e| {
            matches!(
                e.status,
                gl_download::DownloadStatus::Queued
                    | gl_download::DownloadStatus::Downloading
                    | gl_download::DownloadStatus::Paused
            )
        })
        .map(|e| e.id.to_string())
        .collect();
    let history = std::fs::read_to_string(root.join("download_history.json")).unwrap_or_default();

    let horizon = super::launchers::horizon_layout(state).root;
    let official_choice = std::fs::read_to_string(super::launchers::official_choice_file(state))
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());

    Ok(Snapshot {
        protected: protected_files(&live, &history),
        root,
        java,
        runtime_roots,
        horizon,
        appdata: std::env::var_os("APPDATA").map(PathBuf::from),
        official_choice,
        instances,
        settings,
        registered_bedrock,
        running: running_now(state),
        now: SystemTime::now(),
    })
}

// ---------------------------------------------------------------------------
// Decisions
// ---------------------------------------------------------------------------

/// A path as a lookup key: one spelling for either slash and any case.
fn key(path: &Path) -> String {
    path.components()
        .collect::<PathBuf>()
        .to_string_lossy()
        .to_lowercase()
}

fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.components().collect())
}

/// Whether `inner` is `outer` or lies inside it, ignoring case.
fn within(inner: &Path, outer: &Path) -> bool {
    Path::new(&key(inner)).starts_with(key(outer))
}

/// The files of unfinished downloads. The queue doesn't expose destinations,
/// so they come from its history file; `None` when a live one isn't in it.
fn protected_files(live: &[String], history: &str) -> Option<HashSet<String>> {
    if live.is_empty() {
        return Some(HashSet::new());
    }
    let records: Vec<serde_json::Value> = serde_json::from_str(history).ok()?;
    let mut out = HashSet::new();
    for id in live {
        let dest = records
            .iter()
            .find(|r| r["id"].as_str() == Some(id.as_str()))?["req"]["destination"]
            .as_str()?;
        let dest = PathBuf::from(dest);
        out.insert(key(&gl_download::tmp_sibling(&dest)));
        out.insert(key(Path::new(&format!("{}.part", dest.display()))));
        out.insert(key(&dest));
    }
    Some(out)
}

/// What a version's JSON builds on; `None` when the file can't be read.
type Parents = Option<Vec<String>>;

fn parents_of(json: &str) -> Parents {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    Some(
        ["inheritsFrom", "jar"]
            .iter()
            .filter_map(|k| value[*k].as_str())
            .filter(|v| !v.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

/// Every version the `wanted` ones need, lowercased. `None` when one of them
/// can't be read, so nothing may be called unused.
fn used_versions(
    wanted: &[String],
    installed: &HashMap<String, Parents>,
) -> Option<HashSet<String>> {
    let mut used = HashSet::new();
    let mut stack: Vec<String> = wanted.to_vec();
    while let Some(id) = stack.pop() {
        let id = id.trim().to_lowercase();
        if id.is_empty() || !used.insert(id.clone()) {
            continue;
        }
        match installed.get(&id) {
            Some(Some(parents)) => stack.extend(parents.iter().cloned()),
            Some(None) => return None,
            // Not on disk: a loader profile still names its Minecraft version.
            None => {
                if let Some((_, _, mc)) = gl_java::split_loader_profile_id(&id) {
                    stack.push(mc);
                }
            }
        }
    }
    Some(used)
}

fn runtime_major(folder: &str) -> Option<u32> {
    let digits = folder.strip_prefix("java-")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// Runtimes nothing needs. `needed` is `None` when that can't be told.
fn unused_runtimes(
    runtimes: &[(u32, PathBuf)],
    needed: Option<&BTreeSet<u32>>,
    java_paths: &[PathBuf],
    game_running: bool,
) -> Vec<(u32, PathBuf)> {
    let Some(needed) = needed else {
        return Vec::new();
    };
    if game_running {
        return Vec::new();
    }
    runtimes
        .iter()
        .filter(|(major, dir)| {
            let dir = real(dir);
            !needed.contains(major) && !java_paths.iter().any(|p| within(&real(p), &dir))
        })
        .cloned()
        .collect()
}

fn bedrock_removable(name: &str, dir: &Path, registered: &[PathBuf], active: &str) -> bool {
    let dir = real(dir);
    !name.eq_ignore_ascii_case(active.trim()) && !registered.iter().any(|r| within(&real(r), &dir))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rules {
    Plain,
    /// Only half-finished files can go.
    Partials,
    /// Glacier's own `cache` folder; applies to its direct files only.
    Cache,
    /// Everything in it is rebuilt when needed.
    Pictures,
    HorizonDownloads,
    Logs,
    UnusedJava,
}

/// Which "safe to clean" entry a file belongs to, if any.
fn safe_id(
    name: &str,
    rules: Rules,
    age: Duration,
    path: &Path,
    protected: Option<&HashSet<String>>,
) -> Option<&'static str> {
    let name = name.to_ascii_lowercase();
    let partial = name.ends_with(".part") || name.ends_with(".partial.tmp");
    let finished = match rules {
        Rules::Plain => false,
        Rules::Pictures => return Some(SAFE_CACHE),
        Rules::UnusedJava => return Some(SAFE_JAVA),
        Rules::Logs => {
            let log = name.ends_with(".log") || name.ends_with(".log.gz");
            return (log && age > LOG_AGE).then_some(SAFE_LOGS);
        }
        Rules::Partials => partial || name.ends_with(".appx.tmp"),
        Rules::Cache => {
            let text = name
                .strip_suffix(".txt")
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()));
            if text {
                return Some(SAFE_CACHE);
            }
            partial || (name.starts_with("glacier") && name.ends_with("-setup.exe"))
        }
        Rules::HorizonDownloads => {
            partial
                || name.ends_with(".zip")
                || (name.starts_with("server-") && name.ends_with(".jar"))
        }
    };
    (finished && age > DOWNLOAD_AGE && protected.is_some_and(|p| !p.contains(&key(path))))
        .then_some(SAFE_DOWNLOADS)
}

#[derive(Debug, Clone)]
struct Item {
    id: String,
    label: String,
    detail: String,
    dir: PathBuf,
    removable: bool,
}

#[derive(Debug, Default)]
struct Plan {
    items: Vec<Item>,
    unused_java: Vec<(u32, PathBuf)>,
}

/// Real folders directly inside `dir`, with their names.
fn subdirs(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.metadata()
                .is_ok_and(|m| m.is_dir() && !gl_persistence::is_link(&m))
        })
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    out.sort();
    out
}

fn first_non_empty<'a>(values: &[&'a str]) -> Option<&'a str> {
    values.iter().map(|v| v.trim()).find(|v| !v.is_empty())
}

struct HorizonBuild {
    name: String,
    dir: PathBuf,
    official: bool,
}

fn horizon_builds(s: &Snapshot) -> Vec<HorizonBuild> {
    let mut out: Vec<HorizonBuild> = subdirs(&s.horizon.join("builds"))
        .into_iter()
        .map(|(name, dir)| HorizonBuild {
            name,
            dir,
            official: false,
        })
        .collect();
    if let Some(appdata) = &s.appdata {
        let versions = appdata.join("horizon-launcher").join("versions");
        out.extend(
            hz::list_official_builds(appdata)
                .into_iter()
                .map(|b| HorizonBuild {
                    dir: versions.join(&b.id),
                    name: b.id,
                    official: true,
                }),
        );
    }
    out
}

/// `nightly-2026-12-20-c666da0` is "Horizon nightly, Dec 20".
fn horizon_label(build: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let parts: Vec<&str> = build.split('-').collect();
    if let ["nightly", _, month, day, ..] = parts[..] {
        let month = month
            .parse::<usize>()
            .ok()
            .and_then(|m| MONTHS.get(m.wrapping_sub(1)));
        if let (Some(month), Ok(day)) = (month, day.parse::<u8>()) {
            return format!("Horizon nightly, {month} {day}");
        }
    }
    format!("Horizon {build}")
}

fn horizon_items(s: &Snapshot, builds: &[HorizonBuild]) -> Vec<Item> {
    let install = std::fs::read_to_string(hz::HorizonLayout::new(s.horizon.clone()).state_file())
        .ok()
        .and_then(|t| serde_json::from_str::<hz::InstallState>(&t).ok())
        .map(|mut i| {
            i.normalize();
            i
        });
    let official_playing: Vec<String> = s
        .appdata
        .as_ref()
        .map(|a| {
            hz::find_official_install_with(a, s.official_choice.as_deref())
                .map(|o| o.id)
                .into_iter()
                .chain(hz::official_instance_version(a))
                .collect()
        })
        .unwrap_or_default();

    builds
        .iter()
        .map(|b| {
            if b.official {
                // Its launcher's remove command deletes for good, so it is only opened here.
                let used = official_playing.contains(&b.name);
                return Item {
                    id: format!("horizon-official:{}", b.name),
                    label: horizon_label(&b.name),
                    detail: if used {
                        "In use"
                    } else {
                        "Horizon launcher build"
                    }
                    .into(),
                    dir: b.dir.clone(),
                    removable: false,
                };
            }
            let record = install
                .as_ref()
                .and_then(|i| i.installed.iter().find(|r| r.id == b.name));
            let playing = install.as_ref().and_then(|i| {
                i.selected
                    .clone()
                    .or_else(|| i.current.as_ref().map(|c| c.id.clone()))
            });
            let used = playing.as_deref() == Some(b.name.as_str());
            Item {
                id: format!("horizon-build:{}", b.name),
                label: record
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| horizon_label(&b.name)),
                detail: match (record.is_some(), used) {
                    (false, _) => "Horizon build",
                    (true, true) => "In use",
                    (true, false) => "Not selected",
                }
                .into(),
                dir: b.dir.clone(),
                removable: record.is_some() && !used,
            }
        })
        .collect()
}

fn plan(s: &Snapshot) -> Plan {
    let mut items = Vec::new();
    let builds = horizon_builds(s);
    let default_version = s
        .settings
        .as_ref()
        .map(|c| c.default_version.clone())
        .unwrap_or_default();

    for i in &s.instances {
        // An instance that is the whole Java or launcher folder isn't one item.
        if within(&s.java, &i.dir) || within(&s.root, &i.dir) {
            continue;
        }
        let worlds = subdirs(&i.dir.join("saves")).len();
        items.push(Item {
            id: format!("java-instance:{}", i.id),
            label: i.name.clone(),
            detail: match worlds {
                0 => "Java instance".to_string(),
                1 => "Java instance, 1 world".to_string(),
                n => format!("Java instance, {n} worlds"),
            },
            dir: i.dir.clone(),
            removable: false,
        });
    }

    // Minecraft versions.
    let versions = subdirs(&s.java.join("versions"));
    let installed: HashMap<String, Parents> = versions
        .iter()
        .filter_map(|(name, dir)| {
            let json = dir.join(format!("{name}.json"));
            let parents = match std::fs::read_to_string(json) {
                Ok(text) => parents_of(&text),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
                Err(_) => None,
            };
            Some((name.to_lowercase(), parents))
        })
        .collect();
    let mut wanted = vec![default_version.clone()];
    for i in &s.instances {
        wanted.push(i.loader_profile.clone());
        wanted.push(i.version.clone());
    }
    let mut horizon_known = true;
    for b in &builds {
        match hz::build_game_version(&b.dir) {
            Ok(v) => wanted.push(v),
            Err(_) => horizon_known = false,
        }
    }
    let used = used_versions(&wanted, &installed).filter(|_| horizon_known && s.settings.is_some());
    for (name, dir) in versions {
        let (detail, removable) = match &used {
            None => ("Can't tell if it is used", false),
            Some(u) if u.contains(&name.to_lowercase()) => ("In use", false),
            Some(_) => ("No instance uses it", true),
        };
        items.push(Item {
            id: format!("java-version:{name}"),
            label: format!(
                "Minecraft {}",
                gl_integrations::discord::java_version_label(&name)
            ),
            detail: detail.into(),
            dir,
            removable,
        });
    }

    // Bedrock versions. Half-downloaded and half-unpacked ones aren't versions yet.
    for (name, dir) in subdirs(&s.root.join("mc-bedrock-versions")) {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".staging") || lower.contains(".appx") {
            continue;
        }
        let removable = s.settings.as_ref().is_some_and(|c| {
            bedrock_removable(&name, &dir, &s.registered_bedrock, &c.active_bedrock)
        });
        items.push(Item {
            id: format!("bedrock:{name}"),
            label: format!("Bedrock {name}"),
            detail: match (s.settings.is_some(), removable) {
                (false, _) => "Can't tell if it is used",
                (true, true) => "Not active",
                (true, false) => "In use",
            }
            .into(),
            dir,
            removable,
        });
    }

    items.extend(horizon_items(s, &builds));

    // Java runtimes.
    let mut needed = Some(BTreeSet::new());
    for i in &s.instances {
        let Some(version) =
            first_non_empty(&[&i.loader_profile, &i.version, default_version.as_str()])
        else {
            continue;
        };
        match gl_java::read_version_profile(version, &s.java) {
            Ok(profile) => {
                if let Some(n) = needed.as_mut() {
                    n.insert(gl_java::required_major(&profile));
                }
            }
            Err(_) => needed = None,
        }
    }
    for b in &builds {
        match hz::declared_game(&b.dir) {
            Ok(game) => {
                if let Some(n) = needed.as_mut() {
                    n.insert(game.java_major);
                    n.insert(hz::JAVA_MAJOR);
                }
            }
            Err(_) => needed = None,
        }
    }
    let mut seen = HashSet::new();
    let runtimes: Vec<(u32, PathBuf)> = s
        .runtime_roots
        .iter()
        .filter(|r| seen.insert(key(&real(r))))
        .flat_map(|r| subdirs(r))
        .filter_map(|(name, dir)| runtime_major(&name).map(|m| (m, dir)))
        .collect();
    let unused_java = match &s.settings {
        None => Vec::new(),
        Some(c) => {
            let java_paths: Vec<PathBuf> = std::iter::once(c.java_path.as_str())
                .chain(s.instances.iter().filter_map(|i| i.java_path.as_deref()))
                .filter(|p| !p.trim().is_empty())
                .map(PathBuf::from)
                .collect();
            let running = s.running.java || s.running.horizon || s.running.bedrock;
            unused_runtimes(&runtimes, needed.as_ref(), &java_paths, running)
        }
    };

    Plan { items, unused_java }
}

// ---------------------------------------------------------------------------
// Sizes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Group {
    Java,
    Horizon,
    Bedrock,
    Games,
    Backups,
    Safe,
    Clients,
    Other,
}

const GROUPS: [(Group, &str, &str); 8] = [
    (Group::Java, "java", "Java games"),
    (Group::Horizon, "horizon", "Horizon"),
    (Group::Bedrock, "bedrock", "Bedrock versions"),
    (Group::Games, "games", "Glacier games"),
    (Group::Backups, "backups", "Backups"),
    (Group::Safe, "safe", "Safe to clean"),
    (Group::Clients, "clients", "Clients"),
    (Group::Other, "other", "Other"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Game {
    Java,
    Horizon,
    Bedrock,
}

/// What applies inside a folder; children inherit it.
#[derive(Debug, Clone, Copy)]
struct Ctx {
    group: Group,
    rules: Rules,
    item: Option<usize>,
    game: Option<Game>,
}

#[derive(Debug, Clone, Copy, Default)]
struct Mark {
    group: Option<Group>,
    rules: Option<Rules>,
    item: Option<usize>,
    game: Option<Game>,
}

#[derive(Debug)]
struct Target {
    path: PathBuf,
    bytes: u64,
    game: Option<Game>,
}

#[derive(Debug, Default)]
struct Tally {
    groups: HashMap<Group, u64>,
    items: HashMap<usize, u64>,
    safe: HashMap<&'static str, Vec<Target>>,
    java_bytes: u64,
}

impl Tally {
    fn merge(&mut self, other: Tally) {
        for (k, v) in other.groups {
            *self.groups.entry(k).or_default() += v;
        }
        for (k, v) in other.items {
            *self.items.entry(k).or_default() += v;
        }
        for (k, v) in other.safe {
            self.safe.entry(k).or_default().extend(v);
        }
        self.java_bytes += other.java_bytes;
    }

    fn safe_bytes(&self, id: &str) -> u64 {
        if id == SAFE_JAVA {
            return self.java_bytes;
        }
        self.safe
            .get(id)
            .map_or(0, |t| t.iter().map(|t| t.bytes).sum())
    }
}

struct Walker<'a> {
    marks: HashMap<String, Mark>,
    protected: Option<&'a HashSet<String>>,
    now: SystemTime,
}

impl Walker<'_> {
    fn enter(&self, parent: Ctx, dir: &Path) -> Ctx {
        let mut ctx = parent;
        if ctx.rules == Rules::Cache {
            ctx.rules = Rules::Plain;
        }
        if let Some(m) = self.marks.get(&key(dir)) {
            ctx.group = m.group.unwrap_or(ctx.group);
            ctx.rules = m.rules.unwrap_or(ctx.rules);
            ctx.item = m.item.or(ctx.item);
            ctx.game = m.game.or(ctx.game);
        }
        ctx
    }

    /// Counts the files directly in `dir` and returns its real subfolders.
    fn visit(&self, dir: &Path, ctx: Ctx, tally: &mut Tally) -> Vec<(PathBuf, Ctx)> {
        let mut dirs = Vec::new();
        let Ok(entries) = std::fs::read_dir(dir) else {
            return dirs;
        };
        for entry in entries.flatten() {
            // Comes with the folder listing on Windows, and never follows links.
            let Ok(meta) = entry.metadata() else { continue };
            if gl_persistence::is_link(&meta) {
                continue;
            }
            let path = entry.path();
            if meta.is_dir() {
                let child = self.enter(ctx, &path);
                dirs.push((path, child));
                continue;
            }
            let bytes = meta.len();
            if let Some(item) = ctx.item {
                *tally.items.entry(item).or_default() += bytes;
            }
            let age = meta
                .modified()
                .ok()
                .and_then(|m| self.now.duration_since(m).ok())
                .unwrap_or_default();
            let name = entry.file_name().to_string_lossy().into_owned();
            let safe = safe_id(&name, ctx.rules, age, &path, self.protected);
            let group = if safe.is_some() {
                Group::Safe
            } else {
                ctx.group
            };
            *tally.groups.entry(group).or_default() += bytes;
            match safe {
                // Unused Java goes as whole folders, listed by the plan.
                Some(SAFE_JAVA) => tally.java_bytes += bytes,
                Some(id) => tally.safe.entry(id).or_default().push(Target {
                    path,
                    bytes,
                    game: ctx.game,
                }),
                None => {}
            }
        }
        dirs
    }

    fn walk(&self, dir: PathBuf, ctx: Ctx, tally: &mut Tally) {
        let mut stack = vec![(dir, ctx)];
        while let Some((dir, ctx)) = stack.pop() {
            stack.extend(self.visit(&dir, ctx, tally));
        }
    }
}

fn marks(s: &Snapshot, p: &Plan) -> HashMap<String, Mark> {
    let mut marks: HashMap<String, Mark> = HashMap::new();
    let mut mark =
        |path: PathBuf, group: Option<Group>, rules: Option<Rules>, game: Option<Game>| {
            let m = marks.entry(key(&path)).or_default();
            m.group = group.or(m.group);
            m.rules = rules.or(m.rules);
            m.game = game.or(m.game);
        };
    use Group as G;
    use Rules as R;

    mark(s.java.clone(), Some(G::Java), None, Some(Game::Java));
    for name in ["versions", "libraries", "assets", "cache", "downloads"] {
        mark(s.java.join(name), None, Some(R::Partials), None);
    }
    mark(s.java.join("logs"), None, Some(R::Logs), None);
    mark(s.java.join("backups"), Some(G::Backups), None, None);
    for r in &s.runtime_roots {
        mark(r.clone(), Some(G::Java), None, Some(Game::Java));
    }

    mark(
        s.root.join("mc-bedrock-versions"),
        Some(G::Bedrock),
        Some(R::Partials),
        Some(Game::Bedrock),
    );
    mark(s.root.join("Backups"), Some(G::Backups), None, None);
    mark(s.root.join("cache"), None, Some(R::Cache), None);
    mark(
        s.root.join("cache").join("thumbs"),
        None,
        Some(R::Pictures),
        None,
    );
    mark(s.root.join("clients"), Some(G::Clients), None, None);
    mark(s.root.join("games"), Some(G::Games), None, None);
    for (_, game) in subdirs(&s.root.join("games")) {
        mark(game.join("backups"), Some(G::Backups), None, None);
    }

    let h = &s.horizon;
    mark(h.clone(), Some(G::Horizon), None, Some(Game::Horizon));
    mark(h.join("icon-cache"), None, Some(R::Pictures), None);
    mark(h.join("downloads"), None, Some(R::HorizonDownloads), None);
    mark(h.join("game").join("logs"), None, Some(R::Logs), None);
    mark(h.join("game").join("backups"), Some(G::Backups), None, None);
    if let Some(a) = &s.appdata {
        mark(
            a.join("horizon-launcher").join("versions"),
            Some(G::Horizon),
            None,
            Some(Game::Horizon),
        );
    }

    for i in &s.instances {
        if within(&s.java, &i.dir) || within(&s.root, &i.dir) {
            continue;
        }
        mark(
            i.dir.clone(),
            Some(G::Java),
            Some(R::Plain),
            Some(Game::Java),
        );
        mark(i.dir.join("logs"), None, Some(R::Logs), None);
        mark(i.dir.join("backups"), Some(G::Backups), None, None);
        mark(i.dir.join("mod-snapshots"), Some(G::Backups), None, None);
    }
    for (_, dir) in &p.unused_java {
        mark(dir.clone(), None, Some(R::UnusedJava), None);
    }
    for (index, item) in p.items.iter().enumerate() {
        marks.entry(key(&item.dir)).or_default().item = Some(index);
    }
    marks
}

/// The folders to walk, none inside another.
fn scan_roots(s: &Snapshot, p: &Plan) -> Vec<PathBuf> {
    let mut candidates = vec![s.root.clone(), s.java.clone(), s.horizon.clone()];
    candidates.extend(s.runtime_roots.iter().cloned());
    // Only the builds folder of the Horizon launcher: the rest is its own.
    if let Some(a) = &s.appdata {
        candidates.push(a.join("horizon-launcher").join("versions"));
    }
    candidates.extend(
        p.items
            .iter()
            .filter(|i| i.id.starts_with("java-instance:"))
            .map(|i| i.dir.clone()),
    );
    let mut roots: Vec<PathBuf> = Vec::new();
    for c in candidates {
        if roots.iter().any(|r| within(&c, r)) {
            continue;
        }
        roots.retain(|r| !within(r, &c));
        roots.push(c);
    }
    roots
}

fn scan(s: &Snapshot, p: &Plan) -> Tally {
    let walker = Walker {
        marks: marks(s, p),
        protected: s.protected.as_ref(),
        now: s.now,
    };
    let mut total = Tally::default();
    let base = Ctx {
        group: Group::Other,
        rules: Rules::Plain,
        item: None,
        game: None,
    };
    let mut jobs: Vec<(PathBuf, Ctx)> = scan_roots(s, p)
        .into_iter()
        .map(|root| {
            // A root outside the launcher folder takes what its parents would give it.
            let mut chain: Vec<&Path> = root.ancestors().collect();
            chain.reverse();
            let ctx = chain.iter().fold(base, |ctx, dir| walker.enter(ctx, dir));
            (root, ctx)
        })
        .collect();
    // Split two levels down so the threads get pieces of similar size.
    for _ in 0..2 {
        jobs = jobs
            .into_iter()
            .flat_map(|(dir, ctx)| walker.visit(&dir, ctx, &mut total))
            .collect();
    }

    let queue = Mutex::new(jobs);
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..SCAN_THREADS)
            .map(|_| {
                scope.spawn(|| {
                    let mut tally = Tally::default();
                    loop {
                        let job = queue.lock().unwrap_or_else(|e| e.into_inner()).pop();
                        let Some((dir, ctx)) = job else { break };
                        walker.walk(dir, ctx, &mut tally);
                    }
                    tally
                })
            })
            .collect();
        for handle in handles {
            if let Ok(tally) = handle.join() {
                total.merge(tally);
            }
        }
    });
    total
}

/// Size of one folder, links not followed.
fn dir_size(dir: &Path) -> u64 {
    let walker = Walker {
        marks: HashMap::new(),
        protected: None,
        now: SystemTime::now(),
    };
    let mut tally = Tally::default();
    let ctx = Ctx {
        group: Group::Other,
        rules: Rules::Plain,
        item: None,
        game: None,
    };
    walker.walk(dir.to_path_buf(), ctx, &mut tally);
    tally.groups.values().sum()
}

/// Deletes for good, never through a link. Returns the bytes freed and whether
/// everything went.
fn delete_tree(path: &Path) -> (u64, bool) {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) => return (0, e.kind() == std::io::ErrorKind::NotFound),
    };
    if gl_persistence::is_link(&meta) {
        // The link goes; what it points to stays.
        let gone = std::fs::remove_dir(path)
            .or_else(|_| std::fs::remove_file(path))
            .is_ok();
        return (0, gone);
    }
    if !meta.is_dir() {
        return match std::fs::remove_file(path) {
            Ok(()) => (meta.len(), true),
            Err(_) => (0, false),
        };
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return (0, false);
    };
    let (mut freed, mut all) = (0, true);
    for entry in entries.flatten() {
        let (bytes, ok) = delete_tree(&entry.path());
        freed += bytes;
        all &= ok;
    }
    all &= std::fs::remove_dir(path).is_ok();
    (freed, all)
}

/// Deletes one runtime. It is renamed first, so a runtime that can't go
/// completely never looks installed; the next download of that Java clears
/// the leftover.
fn delete_runtime(major: u32, dir: &Path) -> (u64, bool) {
    let aside = dir.with_file_name(format!("java-{major}.part-removed-{}", std::process::id()));
    if std::fs::rename(dir, &aside).is_err() {
        return (0, false);
    }
    delete_tree(&aside)
}

fn java_detail(unused: &[(u32, PathBuf)]) -> String {
    let majors: BTreeSet<u32> = unused.iter().map(|(m, _)| *m).collect();
    let list: Vec<String> = majors.iter().map(u32::to_string).collect();
    format!("Java {}, no instance needs it", list.join(" and "))
}

fn overview(s: &Snapshot, free_bytes: u64) -> StorageOverview {
    let p = plan(s);
    let tally = scan(s, &p);
    let bytes_of = |g: Group| tally.groups.get(&g).copied().unwrap_or(0);

    let groups = GROUPS
        .iter()
        .map(|&(group, id, label)| StorageGroup {
            id,
            label,
            bytes: bytes_of(group),
        })
        .filter(|g| g.bytes > 0 || !matches!(g.id, "clients" | "games" | "other"))
        .collect();

    let safe = SAFE_IDS
        .iter()
        .filter_map(|&id| {
            let bytes = tally.safe_bytes(id);
            if bytes == 0 {
                return None;
            }
            let (label, detail) = match id {
                SAFE_DOWNLOADS => (
                    "Finished downloads",
                    "Installers and archives already used".to_string(),
                ),
                SAFE_CACHE => (
                    "Picture cache",
                    "Mod icons, thumbnails and saved lists".to_string(),
                ),
                SAFE_JAVA => ("Unused Java", java_detail(&p.unused_java)),
                _ => ("Old logs", "Older than 30 days".to_string()),
            };
            Some(StorageSafe {
                id,
                label,
                detail,
                bytes,
                default_on: id != SAFE_LOGS,
            })
        })
        .collect();

    let mut largest: Vec<StorageItem> = p
        .items
        .into_iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let bytes = tally.items.get(&index).copied().unwrap_or(0);
            (bytes > 0).then(|| StorageItem {
                id: item.id,
                label: item.label,
                detail: item.detail,
                bytes,
                action: if item.removable { "remove" } else { "open" },
                path: item.dir.to_string_lossy().into_owned(),
            })
        })
        .collect();
    largest.sort_by_key(|i| std::cmp::Reverse(i.bytes));
    largest.truncate(LARGEST);

    StorageOverview {
        total_bytes: tally.groups.values().sum(),
        free_bytes,
        drive: match s.root.components().next() {
            Some(std::path::Component::Prefix(p)) => p
                .as_os_str()
                .to_string_lossy()
                .trim_start_matches(r"\\?\")
                .to_string(),
            _ => String::new(),
        },
        groups,
        safe,
        largest,
    }
}

fn game_block(running: Running, game: Game) -> Option<&'static str> {
    match game {
        Game::Java if running.java => Some("Close Minecraft Java first."),
        Game::Horizon if running.horizon => Some("Close Horizon first."),
        Game::Bedrock if running.bedrock => Some("Close Minecraft Bedrock first."),
        _ => None,
    }
}

/// Deletes the chosen "safe to clean" entries of a fresh scan.
/// `horizon_busy` leaves alone what a Horizon install may be using.
fn clean(s: &Snapshot, ids: &[String], running: Running, horizon_busy: bool) -> CleanResult {
    let p = plan(s);
    let mut tally = scan(s, &p);
    let mut freed_bytes = 0;
    let mut failed: BTreeSet<String> = BTreeSet::new();
    let busy = "Horizon is busy with another step. Wait for it to finish.";

    for id in SAFE_IDS
        .iter()
        .filter(|id| ids.iter().any(|i| i.as_str() == **id))
    {
        if *id == SAFE_JAVA {
            if running.java || running.horizon || running.bedrock {
                failed.insert("Close the game before removing Java.".into());
            } else if horizon_busy {
                failed.insert(busy.into());
            } else {
                for (major, dir) in &p.unused_java {
                    let (bytes, ok) = delete_runtime(*major, dir);
                    freed_bytes += bytes;
                    if !ok {
                        failed.insert(format!(
                            "Couldn't remove all of Java {major}: some files are in use."
                        ));
                    }
                }
            }
            continue;
        }
        for target in tally.safe.remove(id).unwrap_or_default() {
            if let Some(why) = target.game.and_then(|g| game_block(running, g)) {
                failed.insert(why.into());
                continue;
            }
            if target.game == Some(Game::Horizon) && horizon_busy {
                failed.insert(busy.into());
                continue;
            }
            match std::fs::remove_file(&target.path) {
                Ok(()) => freed_bytes += target.bytes,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    let name = target.path.file_name().unwrap_or_default();
                    failed.insert(format!("Couldn't delete {}: {e}", name.to_string_lossy()));
                }
            }
        }
    }
    CleanResult {
        freed_bytes,
        failed: failed.into_iter().collect(),
    }
}

/// The item `id` names and the game that uses it, if a fresh plan says it may
/// be removed.
fn removable_item(s: &Snapshot, id: &str) -> Result<(Item, Game), String> {
    let item = plan(s)
        .items
        .into_iter()
        .find(|i| i.id == id && i.removable)
        .ok_or("That item can't be removed. It may be in use now.")?;
    let (kind, name) = id.split_once(':').ok_or("Unknown item.")?;
    super::safe_file_name(name)?;
    let (parent, game) = match kind {
        "java-version" => (s.java.join("versions"), Game::Java),
        "bedrock" => (s.root.join("mc-bedrock-versions"), Game::Bedrock),
        "horizon-build" => (s.horizon.join("builds"), Game::Horizon),
        _ => return Err("That item can't be removed here.".into()),
    };
    super::ensure_direct_child(&parent, &item.dir)?;
    Ok((item, game))
}

#[cfg(windows)]
fn free_space(path: &Path) -> u64 {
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

    let existing = path.ancestors().find(|p| p.is_dir()).unwrap_or(path);
    let wide: Vec<u16> = existing
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free = 0u64;
    let mut total = 0u64;
    let mut total_free = 0u64;
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, &mut total_free) };
    if ok != 0 {
        free
    } else {
        0
    }
}

#[cfg(not(windows))]
fn free_space(_path: &Path) -> u64 {
    0
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

#[tauri::command(async)]
pub fn storage_overview(state: State<'_, AppState>) -> Result<StorageOverview, String> {
    let s = snapshot(&state)?;
    let free = free_space(&s.root);
    Ok(overview(&s, free))
}

#[tauri::command(async)]
pub fn storage_clean(state: State<'_, AppState>, ids: Vec<String>) -> Result<CleanResult, String> {
    if ids.iter().any(|id| !SAFE_IDS.contains(&id.as_str())) {
        return Err("Unknown clean-up choice. Reload this page and try again.".into());
    }
    // Held for the whole clean-up so no Horizon install starts under it.
    let horizon = super::launchers::begin_horizon_op().ok();
    let s = snapshot(&state)?;
    Ok(clean(&s, &ids, running_now(&state), horizon.is_none()))
}

#[tauri::command(async)]
pub fn storage_remove(state: State<'_, AppState>, id: String) -> Result<RemoveResult, String> {
    let s = snapshot(&state)?;
    let (item, game) = removable_item(&s, &id)?;
    // A Horizon install also uses the Java versions folder.
    let guard = if game != Game::Bedrock {
        Some(super::launchers::begin_horizon_op()?)
    } else {
        None
    };
    if let Some(why) = game_block(running_now(&state), game) {
        return Err(why.into());
    }
    let freed_bytes = dir_size(&item.dir);
    gl_persistence::recycle(&item.dir)
        .map_err(|e| format!("Couldn't remove {}: {e}", item.label))?;
    drop(guard);
    if game == Game::Horizon {
        // The folder is already in the bin; this only forgets the build.
        if let Some((_, build)) = id.split_once(':') {
            super::launchers::horizon_remove_build(state.clone(), build.to_string())?;
        }
    }
    Ok(RemoveResult { freed_bytes })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("gl-storage-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, path: &str, text: &str) -> PathBuf {
            let file = self.0.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, text).unwrap();
            file
        }

        fn version(&self, id: &str, json: &str) {
            self.write(&format!("java/versions/{id}/{id}.json"), json);
        }

        /// A snapshot taken `days` after the files were written.
        fn snapshot(&self, days: u64) -> Snapshot {
            let root = self.0.clone();
            Snapshot {
                java: root.join("java"),
                runtime_roots: vec![root.join("runtimes")],
                horizon: root.join("clients").join("horizon"),
                appdata: None,
                official_choice: None,
                instances: Vec::new(),
                settings: Some(Settings::default()),
                registered_bedrock: Vec::new(),
                running: Running::default(),
                protected: Some(HashSet::new()),
                now: SystemTime::now() + Duration::from_secs(days * 24 * 60 * 60),
                root,
            }
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn removable(s: &Snapshot) -> Vec<String> {
        let mut ids: Vec<String> = plan(s)
            .items
            .into_iter()
            .filter(|i| i.removable)
            .map(|i| i.id)
            .collect();
        ids.sort();
        ids
    }

    fn all_ids() -> Vec<String> {
        SAFE_IDS.iter().map(|s| s.to_string()).collect()
    }

    fn instance(dir: PathBuf, profile: &str) -> Instance {
        Instance {
            id: "a".into(),
            name: "A".into(),
            dir,
            loader_profile: profile.into(),
            ..Default::default()
        }
    }

    #[test]
    fn builds_have_names_people_can_read() {
        assert_eq!(
            horizon_label("nightly-2026-12-20-c666da0"),
            "Horizon nightly, Dec 20"
        );
        assert_eq!(
            horizon_label("nightly-x-99-1-a"),
            "Horizon nightly-x-99-1-a"
        );
        assert_eq!(horizon_label("v1.2"), "Horizon v1.2");
    }

    #[test]
    fn keeps_the_parents_of_used_versions() {
        let t = Scratch::new("parents");
        let fabric = "fabric-loader-0.16.9-1.21.4";
        t.version(fabric, r#"{"inheritsFrom":"1.21.4"}"#);
        t.version("1.21.4", r#"{"jar":"base"}"#);
        t.version("base", "{}");
        t.version("1.20.1", "{}");
        let mut s = t.snapshot(0);
        s.instances = vec![instance(t.0.join("java/instances/a"), fabric)];
        assert_eq!(removable(&s), ["java-version:1.20.1"]);
    }

    #[test]
    fn nothing_is_removable_when_settings_or_a_used_version_cannot_be_read() {
        let t = Scratch::new("unknown");
        t.version("1.20.1", "{}");
        t.write("mc-bedrock-versions/1.21.0/a", "x");
        t.write("runtimes/java-8/bin/javaw.exe", "x");

        let mut s = t.snapshot(0);
        s.settings = None;
        assert!(removable(&s).is_empty());
        assert!(plan(&s).unused_java.is_empty());

        t.version("broken", "not json");
        let mut s = t.snapshot(0);
        s.instances = vec![instance(t.0.join("java/instances/a"), "broken")];
        assert_eq!(removable(&s), ["bedrock:1.21.0"]);
        assert!(plan(&s).unused_java.is_empty());
    }

    #[test]
    fn the_registered_and_active_bedrock_folders_stay() {
        let t = Scratch::new("bedrock");
        for name in ["1.0", "2.0", "3.0", "4.0.staging", "5.0.appx.tmp"] {
            t.write(&format!("mc-bedrock-versions/{name}/a"), "x");
        }
        let mut s = t.snapshot(0);
        s.registered_bedrock = vec![t.0.join("mc-bedrock-versions").join("1.0")];
        s.settings = Some(Settings {
            active_bedrock: "2.0".into(),
            ..Default::default()
        });
        assert_eq!(removable(&s), ["bedrock:3.0"]);
        assert!(removable_item(&s, "bedrock:1.0").is_err());
        assert!(removable_item(&s, "bedrock:3.0").is_ok());
    }

    #[test]
    fn unused_java_respects_paths_needs_and_running_games() {
        let t = Scratch::new("runtimes");
        let eight = t.write("runtimes/java-8/bin/javaw.exe", "x");
        t.write("runtimes/java-21/bin/javaw.exe", "x");
        let list = vec![
            (8, t.0.join("runtimes/java-8")),
            (21, t.0.join("runtimes/java-21")),
        ];
        let needed = BTreeSet::from([21]);
        assert_eq!(unused_runtimes(&list, Some(&needed), &[], false), list[..1]);
        assert!(unused_runtimes(&list, Some(&needed), &[eight], false).is_empty());
        assert!(unused_runtimes(&list, Some(&needed), &[], true).is_empty());
        assert!(unused_runtimes(&list, None, &[], false).is_empty());
        assert_eq!(runtime_major("java-21.part-1-2"), None);
    }

    #[test]
    fn lost_settings_are_noticed() {
        let t = Scratch::new("lost");
        assert!(!settings_were_lost(&t.0));
        t.write("settings.json.corrupt", "x");
        assert!(settings_were_lost(&t.0));
        t.write("settings.json", "{}");
        assert!(!settings_were_lost(&t.0));
    }

    #[test]
    fn a_removed_runtime_leaves_nothing_behind() {
        let t = Scratch::new("runtime-gone");
        t.write("runtimes/java-8/bin/javaw.exe", "xx");
        let dir = t.0.join("runtimes").join("java-8");
        assert_eq!(delete_runtime(8, &dir), (2, true));
        assert!(subdirs(&t.0.join("runtimes")).is_empty());
    }

    #[test]
    fn exports_and_shared_game_files_are_never_offered() {
        let t = Scratch::new("never");
        let export = t.write("exports/pack.zip.part", "x");
        let asset = t.write("java/cache/assets/objects/aa/hash", "x");
        let save = t.write("java/instances/a/saves/w/level.part", "x");
        let leftover = t.write("java/libraries/lib.jar.part", "x");
        let setup = t.write("cache/glacier-launcher-v2-setup.exe", "x");
        let mut s = t.snapshot(2);
        s.instances = vec![instance(t.0.join("java/instances/a"), "")];
        let result = clean(&s, &all_ids(), Running::default(), false);
        assert!(export.exists() && asset.exists() && save.exists());
        assert!(!leftover.exists() && !setup.exists());
        assert_eq!(result.freed_bytes, 2);
        assert!(result.failed.is_empty());
    }

    #[test]
    fn active_and_recent_downloads_are_skipped() {
        let t = Scratch::new("active");
        let zip = t.write("clients/horizon/downloads/a.zip", "xx");
        let tmp = gl_download::tmp_sibling(&zip);
        std::fs::write(&tmp, "x").unwrap();
        let other = t.write("clients/horizon/downloads/b.zip", "xxx");
        let history = serde_json::json!([{ "id": "1", "req": { "destination": zip } }]).to_string();

        let live = ["1".to_string()];
        let mut s = t.snapshot(2);
        s.protected = protected_files(&live, &history);
        assert_eq!(scan(&s, &plan(&s)).safe_bytes(SAFE_DOWNLOADS), 3);

        // A live download the history doesn't know: offer nothing.
        s.protected = protected_files(&["2".to_string()], &history);
        assert_eq!(scan(&s, &plan(&s)).safe_bytes(SAFE_DOWNLOADS), 0);

        // Just finished: may still be unpacking.
        let s = t.snapshot(0);
        assert_eq!(scan(&s, &plan(&s)).safe_bytes(SAFE_DOWNLOADS), 0);
        assert!(other.exists() && tmp.exists());
    }

    #[test]
    fn a_running_game_blocks_its_own_files() {
        let t = Scratch::new("running");
        let log = t.write("java/logs/old.log", "x");
        let s = t.snapshot(40);
        let running = Running {
            java: true,
            ..Default::default()
        };
        let result = clean(&s, &all_ids(), running, false);
        assert!(log.exists());
        assert!(!result.failed.is_empty());
    }

    #[test]
    fn every_byte_is_counted_once() {
        let t = Scratch::new("once");
        t.write("java/instances/a/saves/w/level.dat", "1234");
        t.write("java/instances/a/mod-snapshots/1/m.jar", "12");
        t.write("cache/thumbs/t.jpg", "123");
        t.write("exports/e.json", "1");
        let mut s = t.snapshot(0);
        s.instances = vec![instance(t.0.join("java/instances/a"), "")];
        let o = overview(&s, 0);
        assert_eq!(o.total_bytes, 10);
        let of = |id: &str| o.groups.iter().find(|g| g.id == id).map_or(0, |g| g.bytes);
        assert_eq!(
            (of("java"), of("backups"), of("safe"), of("other")),
            (4, 2, 3, 1)
        );
        assert_eq!(o.largest[0].bytes, 6);
    }

    #[test]
    fn our_games_have_their_own_group_and_are_not_java() {
        let t = Scratch::new("games");
        t.write("games/g/versions/1.0/game.exe", "12345");
        t.write("games/g/backups/1/save.txt", "12");
        let o = overview(&t.snapshot(0), 0);
        let of = |id: &str| o.groups.iter().find(|g| g.id == id).map_or(0, |g| g.bytes);
        assert_eq!((of("games"), of("backups"), of("other")), (5, 2, 0));
        assert!(!is_java("game:lost-in-the-forest") && !is_java(hz::PROCESS_KEY));
        assert!(is_java("1234"));
    }

    #[cfg(windows)]
    #[test]
    fn a_junction_is_not_counted_or_deleted_through() {
        let t = Scratch::new("junction");
        let kept = t.write("outside/keep.txt", "1234567");
        t.write("runtimes/java-8/a", "1");
        let link = t.0.join("runtimes").join("java-8").join("link");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(t.0.join("outside"))
            .output()
            .unwrap();
        assert!(made.status.success());
        let dir = t.0.join("runtimes").join("java-8");
        assert_eq!(dir_size(&dir), 1);
        assert_eq!(delete_tree(&dir), (1, true));
        assert!(!dir.exists());
        assert!(kept.exists());
    }
}
