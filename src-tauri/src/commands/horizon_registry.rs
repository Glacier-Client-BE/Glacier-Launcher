//! Horizon's mod browser: the registry (`index.json` of horizon-rust/horizon-mods)
//! for Horizon's own packs, and Modrinth for resource packs and data packs.
//!
//! Every install is checked before anything reaches the game folder: the
//! download's size and SHA-256 (registry) or SHA-512 (Modrinth) must match what
//! the source lists, or nothing is written. What was installed, from where and
//! with which checksum is kept in `mod-browser.json` beside `options.txt`.
//!
//! A registry project that lists a minisign public key (`key`) and a file that
//! lists a signature (`signature`) is installed only when the downloaded bytes
//! verify against that key. A project or file with only one of the two is not
//! installed, because it can't be trusted either way. Records keep a `signed`
//! flag, set only after a successful check.

use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gl_clients::horizon as hz;
use gl_clients::horizon_content as hc;
use gl_modpack::curseforge::JAVA_CLASS_RESOURCE_PACKS;
use gl_modpack::models::{CfAddon, MrProject};
use gl_modpack::modrinth::SearchFilters;
use gl_modpack::CurseForgeClient;
use gl_modpack::ModrinthClient;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};
use tauri::State;

use super::horizon_instances;
use super::horizon_modpacks::{self, PackMod};
use super::launchers::horizon_game_dir;
use crate::state::AppState;

const INDEX_URL: &str = "https://horizon-rust.github.io/horizon-mods/index.json";
/// Overrides the registry address: an `https://` address, or a file on disk.
const INDEX_ENV: &str = "HORIZON_MOD_INDEX";
const INDEX_MAX_AGE: Duration = Duration::from_secs(10 * 60);
const INDEX_CACHE: &str = "horizon-index.json";
const MOD_BROWSER_DIR: &str = "mod-browser";
const RECORDS_FILE: &str = "mod-browser.json";
const MAX_INDEX_BYTES: u64 = 32 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MODRINTH_BASE: &str = "https://api.modrinth.com/v2";
const MODRINTH_CDN: &str = "https://cdn.modrinth.com/";
const USER_AGENT: &str = "GlacierLauncher/1.0 (glacier-launcher)";
const TOP_TAGS: usize = 30;
/// CurseForge's id for Minecraft Java Edition.
const JAVA_GAME_ID: i32 = 432;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Mod,
    Modpack,
    ResourcePack,
    Shader,
    DataPack,
}

impl Kind {
    fn parse(key: &str) -> Result<Self, String> {
        match key {
            "mod" => Ok(Self::Mod),
            "modpack" => Ok(Self::Modpack),
            "resourcepack" => Ok(Self::ResourcePack),
            "shader" => Ok(Self::Shader),
            "datapack" => Ok(Self::DataPack),
            _ => Err(format!("Unknown pack kind: {key}")),
        }
    }

    /// The registry's kind name, also the key the UI sends.
    fn key(self) -> &'static str {
        match self {
            Self::Mod => "mod",
            Self::Modpack => "modpack",
            Self::ResourcePack => "resourcepack",
            Self::Shader => "shader",
            Self::DataPack => "datapack",
        }
    }

    /// The file extension a pack of this kind has, without the dot.
    fn ext(self) -> &'static str {
        match self {
            Self::Mod => "hmod",
            Self::Modpack => "hpack",
            Self::ResourcePack | Self::DataPack => "zip",
            Self::Shader => "hshader",
        }
    }

    /// Modrinth's project type for this kind, when Modrinth is a source.
    fn modrinth_facet(self) -> Option<&'static str> {
        match self {
            Self::ResourcePack => Some("resourcepack"),
            Self::DataPack => Some("datapack"),
            _ => None,
        }
    }

    /// Every kind can be installed. A modpack becomes an instance; see `install_modpack`.
    fn installable(self) -> bool {
        true
    }

    fn allows_source(self, source: &str) -> bool {
        match source {
            "horizon" => true,
            "modrinth" => self.modrinth_facet().is_some(),
            // CurseForge is searched for resource packs only (Java resource packs load in Horizon).
            "curseforge" => self == Self::ResourcePack,
            _ => false,
        }
    }

    fn categories(self) -> &'static [&'static str] {
        const MODS: &[&str] = &[
            "adventure",
            "decoration",
            "economy",
            "equipment",
            "food",
            "game-mechanics",
            "library",
            "magic",
            "management",
            "minigame",
            "mobs",
            "optimization",
            "social",
            "storage",
            "technology",
            "transportation",
            "utility",
            "worldgen",
        ];
        const MODPACKS: &[&str] = &[
            "adventure",
            "challenging",
            "combat",
            "kitchen-sink",
            "lightweight",
            "magic",
            "multiplayer",
            "optimization",
            "quests",
            "technology",
        ];
        const RESOURCE: &[&str] = &[
            "8x",
            "16x",
            "32x",
            "48x",
            "64x",
            "128x",
            "256x",
            "512x",
            "audio",
            "blocks",
            "combat",
            "core-shaders",
            "decoration",
            "entities",
            "environment",
            "equipment",
            "fonts",
            "gui",
            "items",
            "locale",
            "models",
            "realistic",
            "simplistic",
            "themed",
            "tweaks",
            "utility",
            "vanilla-like",
        ];
        const SHADERS: &[&str] = &[
            "cartoon",
            "fantasy",
            "realistic",
            "semi-realistic",
            "vanilla-like",
            "atmosphere",
            "bloom",
            "colored-lighting",
            "foliage",
            "path-tracing",
            "pbr",
            "reflections",
            "shadows",
            "potato",
            "low",
            "medium",
            "high",
            "screenshot",
        ];
        match self {
            Self::Mod | Self::DataPack => MODS,
            Self::Modpack => MODPACKS,
            Self::ResourcePack => RESOURCE,
            Self::Shader => SHADERS,
        }
    }
}

// ---------------------------------------------------------------------------
// The registry index (schema 1)
// ---------------------------------------------------------------------------

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Index {
    schema: u32,
    generated: Option<String>,
    projects: Vec<Project>,
    revoked: Vec<Revoked>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
struct Project {
    id: String,
    kind: String,
    name: String,
    summary: String,
    description: String,
    authors: Vec<String>,
    license: String,
    source: String,
    icon: String,
    key: Option<String>,
    downloads: Option<u64>,
    updated: Option<String>,
    categories: Vec<String>,
    tags: Vec<String>,
    versions: Vec<Version>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
struct Version {
    version: String,
    game: String,
    file: Option<VersionFile>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
struct VersionFile {
    name: String,
    url: String,
    size: u64,
    sha256: String,
    signature: Option<String>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
struct Revoked {
    id: String,
    sha256: Option<String>,
    reason: String,
}

/// Parses `index.json`. A schema this launcher doesn't know is refused rather than misread.
pub fn parse_index(text: &str) -> Result<Index, String> {
    let index: Index = serde_json::from_str(text)
        .map_err(|e| format!("Horizon's registry index can't be read: {e}"))?;
    if index.schema > 1 {
        return Err("Horizon's registry needs a newer version of Horizon: update Horizon.".into());
    }
    if index.schema != 1 {
        return Err("Horizon's registry index has an unknown schema.".into());
    }
    Ok(index)
}

/// Why a file (or, with `sha256` None, a whole project) was taken down.
fn revocation(index: &Index, id: &str, sha256: Option<&str>) -> Option<String> {
    index
        .revoked
        .iter()
        .find(|r| {
            r.id == id
                && match &r.sha256 {
                    None => true,
                    Some(s) => sha256.is_some_and(|x| x.eq_ignore_ascii_case(s)),
                }
        })
        .map(|r| {
            if r.reason.trim().is_empty() {
                "removed by Horizon's registry".to_string()
            } else {
                r.reason.clone()
            }
        })
}

// ---------------------------------------------------------------------------
// Search results
// ---------------------------------------------------------------------------

/// One result card. `installable` says whether Install may be offered.
#[derive(Serialize, Clone, Debug)]
pub struct Hit {
    pub source: String,
    pub project: String,
    pub name: String,
    pub summary: String,
    pub author: String,
    pub icon: String,
    pub downloads: Option<u64>,
    pub updated: Option<String>,
    pub categories: Vec<String>,
    pub tags: Vec<String>,
    pub license: String,
    pub page_url: String,
    /// The version the card shows (installable one, else the newest).
    pub version: Option<String>,
    pub game: Option<String>,
    pub installable: bool,
    pub reason: Option<String>,
    /// Made by Horizon itself (author Horizon, source under github.com/horizon-rust).
    pub official: bool,
    /// Signed by its author; the signature is checked on install.
    pub signed: bool,
    /// Whether the pack has a version made for the game (kept for the "Show everything" filter).
    #[serde(skip)]
    runs: bool,
}

#[derive(Serialize, Debug)]
pub struct SearchResult {
    pub source: String,
    pub kind: String,
    pub results: Vec<Hit>,
    pub categories: Vec<String>,
    pub tags: Vec<String>,
    pub index_generated: Option<String>,
}

#[derive(Deserialize, Debug)]
pub struct SearchArgs {
    pub kind: String,
    #[serde(default = "default_source")]
    pub source: String,
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub show_all: bool,
}

fn default_source() -> String {
    "horizon".to_string()
}

/// `game` is the Minecraft version of the build that plays; packs made for
/// other versions are not offered by default.
fn registry_hit(index: &Index, p: &Project, kind: Kind, game: &str) -> Hit {
    let runnable = p
        .versions
        .iter()
        .find(|v| v.game == game && v.file.is_some());
    let shown = runnable.or_else(|| p.versions.iter().find(|v| v.file.is_some()));
    let taken = revocation(index, &p.id, None);
    let (installable, reason) = if let Some(r) = taken {
        (false, Some(format!("Taken down: {r}")))
    } else if !kind.installable() {
        (
            false,
            Some("Importing Horizon modpacks isn't in this build yet.".to_string()),
        )
    } else if let Some(v) = runnable {
        match revocation(index, &p.id, v.file.as_ref().map(|f| f.sha256.as_str())) {
            Some(r) => (false, Some(format!("Taken down: {r}"))),
            None => (true, None),
        }
    } else {
        (false, Some(format!("No version is made for {game}.")))
    };
    Hit {
        source: "horizon".into(),
        project: p.id.clone(),
        name: if p.name.trim().is_empty() {
            p.id.clone()
        } else {
            p.name.clone()
        },
        summary: p.summary.clone(),
        author: p.authors.join(", "),
        icon: p.icon.clone(),
        downloads: p.downloads,
        updated: p.updated.clone(),
        categories: p.categories.clone(),
        tags: p.tags.clone(),
        license: p.license.clone(),
        page_url: p.source.clone(),
        version: shown.map(|v| v.version.clone()),
        game: shown.map(|v| v.game.clone()),
        installable,
        reason,
        official: p.authors.iter().any(|a| a == "Horizon")
            && p.source.starts_with("https://github.com/horizon-rust/"),
        signed: p.key.is_some()
            && shown.is_some_and(|v| v.file.as_ref().is_some_and(|f| f.signature.is_some())),
        runs: runnable.is_some() || kind == Kind::Modpack,
    }
}

/// Keeps the hits that match the words (all of them, in name, summary, id,
/// author or tags), that have every picked category and tag, and that run
/// unless `show_all`. Sorted by downloads, then name.
fn filter_hits(
    hits: Vec<Hit>,
    query: &str,
    categories: &[String],
    tags: &[String],
    show_all: bool,
) -> Vec<Hit> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut out: Vec<Hit> = hits
        .into_iter()
        .filter(|h| {
            if !show_all && !h.runs {
                return false;
            }
            let haystack = format!(
                "{} {} {} {} {}",
                h.name,
                h.summary,
                h.project,
                h.author,
                h.tags.join(" ")
            )
            .to_lowercase();
            words.iter().all(|w| haystack.contains(w.as_str()))
                && categories.iter().all(|c| h.categories.contains(c))
                && tags.iter().all(|t| h.tags.contains(t))
        })
        .collect();
    out.sort_by(|a, b| {
        b.downloads
            .unwrap_or(0)
            .cmp(&a.downloads.unwrap_or(0))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

/// The most used tags of a kind's projects, for the Filters panel.
fn top_tags(index: &Index, kind: Kind) -> Vec<String> {
    let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for p in index.projects.iter().filter(|p| p.kind == kind.key()) {
        for t in &p.tags {
            *counts.entry(t.as_str()).or_insert(0) += 1;
        }
    }
    let mut tags: Vec<(&str, usize)> = counts.into_iter().collect();
    tags.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    tags.into_iter()
        .take(TOP_TAGS)
        .map(|(t, _)| t.to_string())
        .collect()
}

fn modrinth_hit(p: &MrProject, facet: &str, game: &str) -> Hit {
    Hit {
        source: "modrinth".into(),
        project: p.id.clone(),
        name: p.title.clone(),
        summary: p.description.clone(),
        author: p.author.clone(),
        icon: p.icon_url.clone(),
        downloads: Some(p.downloads.max(0) as u64),
        updated: None,
        categories: Vec::new(),
        tags: Vec::new(),
        license: String::new(),
        page_url: format!("https://modrinth.com/{facet}/{}", p.slug),
        version: None,
        game: Some(game.to_string()),
        installable: true,
        reason: None,
        official: false,
        signed: false,
        runs: true,
    }
}

// ---------------------------------------------------------------------------
// Installed records
// ---------------------------------------------------------------------------

/// One installed pack, as `mod-browser.json` keeps it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub kind: String,
    pub source: String,
    pub project: String,
    pub name: String,
    pub version: String,
    pub file: String,
    /// Path under the game folder, with `/` separators.
    pub target: String,
    pub checksum_algo: String,
    pub checksum: String,
    #[serde(default)]
    pub world: Option<String>,
    #[serde(default)]
    pub signed: bool,
    #[serde(default)]
    pub installed_at: u64,
}

/// `mod-browser.json`. The Horizon launcher keeps its own list there too
/// (`entries`); every key Glacier doesn't own is kept as it was, so a save
/// never wipes that launcher's records.
#[derive(Serialize, Deserialize, Default)]
struct Records {
    #[serde(default)]
    installed: Vec<Installed>,
    #[serde(flatten)]
    other: serde_json::Map<String, serde_json::Value>,
}

#[derive(Serialize, Debug)]
pub struct InstalledView {
    #[serde(flatten)]
    pub pack: Installed,
    /// The newest version this launcher would install, when it could be found.
    pub latest: Option<String>,
    pub update_available: bool,
}

fn load_records(game: &Path) -> Result<Vec<Installed>, String> {
    match std::fs::read_to_string(game.join(RECORDS_FILE)) {
        Ok(text) => serde_json::from_str::<Records>(&text)
            .map(|r| r.installed)
            .map_err(|e| format!("{RECORDS_FILE} is damaged ({e}); move it aside and try again.")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.to_string()),
    }
}

fn save_records(game: &Path, installed: &[Installed]) -> Result<(), String> {
    // Keep what else is in the file (the Horizon launcher's `entries`).
    let other = match std::fs::read_to_string(game.join(RECORDS_FILE)) {
        Ok(text) => serde_json::from_str::<Records>(&text)
            .map(|r| r.other)
            .map_err(|e| {
                format!("{RECORDS_FILE} is damaged ({e}); move it aside and try again.")
            })?,
        Err(_) => serde_json::Map::new(),
    };
    let text = serde_json::to_string_pretty(&Records {
        installed: installed.to_vec(),
        other,
    })
    .map_err(|e| e.to_string())?;
    write_atomic(&game.join(RECORDS_FILE), text.as_bytes())
}

fn same_pack(r: &Installed, kind: Kind, source: &str, project: &str, world: Option<&str>) -> bool {
    r.kind == kind.key()
        && r.source == source
        && r.project == project
        && r.world.as_deref() == world
}

/// A record's target as a path under the game folder. Refuses anything that
/// is not a plain relative path, in case the record file was edited by hand.
fn record_path(game: &Path, target: &str) -> Result<PathBuf, String> {
    let rel = Path::new(target);
    if target.is_empty() || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(format!("A record points outside the game folder: {target}"));
    }
    Ok(game.join(rel))
}

// ---------------------------------------------------------------------------
// Checks: hashes, file names, addresses
// ---------------------------------------------------------------------------

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub fn sha512_hex(bytes: &[u8]) -> String {
    hex(&Sha512::digest(bytes))
}

pub fn sha1_hex(bytes: &[u8]) -> String {
    hex(&Sha1::digest(bytes))
}

/// Whether `bytes` hash to `expected` under `algo` (`sha256` or `sha512`). An empty expectation never matches.
pub fn checksum_matches(algo: &str, bytes: &[u8], expected: &str) -> bool {
    if expected.trim().is_empty() {
        return false;
    }
    let actual = match algo {
        "sha256" => sha256_hex(bytes),
        "sha512" => sha512_hex(bytes),
        "sha1" => sha1_hex(bytes),
        _ => return false,
    };
    actual.eq_ignore_ascii_case(expected.trim())
}

const RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// A pack's file name, checked to be one plain name with the kind's extension.
pub fn safe_file_name(name: &str, ext: &str) -> Result<String, String> {
    let bad = || format!("The file name \"{name}\" isn't one Horizon accepts.");
    if name.is_empty() || name.len() > 160 {
        return Err(bad());
    }
    if name.starts_with('.') || name.ends_with('.') || name.ends_with(' ') || name.starts_with(' ')
    {
        return Err(bad());
    }
    if name
        .chars()
        .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
    {
        return Err(bad());
    }
    let suffix = format!(".{ext}");
    if name.len() <= suffix.len() || !name.to_ascii_lowercase().ends_with(&suffix) {
        return Err(bad());
    }
    let stem = name[..name.len() - suffix.len()].to_ascii_uppercase();
    if RESERVED_NAMES.contains(&stem.as_str()) {
        return Err(bad());
    }
    Ok(name.to_string())
}

/// A registry file's address: `https://github.com/<owner>/<repo>/releases/download/<tag>/<name>`.
pub fn registry_url_ok(url: &str, file_name: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://github.com/") else {
        return false;
    };
    let parts: Vec<&str> = rest.split('/').collect();
    parts.len() == 6
        && parts[2] == "releases"
        && parts[3] == "download"
        && parts[5] == file_name
        && parts[..5]
            .iter()
            .all(|p| !p.is_empty() && *p != "." && *p != "..")
}

/// A plain name for a world folder: no separators, not hidden.
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
}

fn valid_project_id(source: &str, id: &str) -> bool {
    match source {
        "horizon" => hc::valid_id(id),
        "modrinth" => (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric()),
        _ => false,
    }
}

/// Where a pack of this kind goes, relative to the game folder.
fn target_rel(
    kind: Kind,
    project: &str,
    file_name: &str,
    world: Option<&str>,
) -> Result<String, String> {
    match kind {
        Kind::Mod => Ok(format!("horizon-mods/{project}.hmod")),
        Kind::Shader => Ok(format!("shaderpacks/{file_name}")),
        Kind::ResourcePack => Ok(format!("resourcepacks/{file_name}")),
        Kind::DataPack => {
            let world = world.ok_or("Choose the world to install this data pack into.")?;
            Ok(format!("saves/{world}/datapacks/{file_name}"))
        }
        Kind::Modpack => Err("Importing Horizon modpacks isn't in this build yet.".into()),
    }
}

fn check_world(game: &Path, world: &str) -> Result<String, String> {
    if !plain_name(world) {
        return Err("That world name isn't valid.".into());
    }
    if !game.join("saves").join(world).is_dir() {
        return Err(format!("{world} isn't a world in Horizon's saves folder."));
    }
    Ok(world.to_string())
}

fn ensure_horizon_stopped(state: &AppState) -> Result<(), String> {
    if state.java_processes.pid_of(hz::PROCESS_KEY).is_some() {
        return Err("Close Horizon before changing its packs.".into());
    }
    Ok(())
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Writes `bytes` to `path` through a `.part` file, so a cut-off write never leaves a half file.
pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let name = path
        .file_name()
        .ok_or("A file path has no name.")?
        .to_string_lossy()
        .into_owned();
    let part = path.with_file_name(format!(".{name}.part"));
    std::fs::write(&part, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&part, path).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        e.to_string()
    })
}

/// Turns a content mod on or off in `horizon-mods.txt`.
fn set_mod_switch(game: &Path, id: &str, enabled: bool) -> Result<(), String> {
    let file = game.join(hc::SWITCH_FILE);
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    write_atomic(&file, hc::set_switch(&text, id, enabled).as_bytes())
}

// ---------------------------------------------------------------------------
// Network: the registry index, Modrinth versions, downloads
// ---------------------------------------------------------------------------

async fn fetch_bytes(state: &AppState, url: &str, max: u64) -> Result<Vec<u8>, String> {
    let resp = state
        .http
        .get(url)
        .header("User-Agent", USER_AGENT)
        .send()
        .await
        .map_err(|e| format!("Could not reach {url}: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("{url} answered HTTP {}", status.as_u16()));
    }
    if resp.content_length().is_some_and(|n| n > max) {
        return Err("The download is larger than Horizon allows.".into());
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max {
        return Err("The download is larger than Horizon allows.".into());
    }
    Ok(bytes.to_vec())
}

/// Loads the registry index: from `HORIZON_MOD_INDEX` when set, else the cached
/// copy when it is under ten minutes old, else the registry. Offline, the
/// last copy is used.
async fn load_index(state: &AppState, game: &Path) -> Result<Index, String> {
    if let Ok(src) = std::env::var(INDEX_ENV) {
        let src = src.trim().to_string();
        if !src.is_empty() {
            let text = if src.starts_with("https://") {
                String::from_utf8(fetch_bytes(state, &src, MAX_INDEX_BYTES).await?)
                    .map_err(|e| e.to_string())?
            } else {
                std::fs::read_to_string(&src).map_err(|e| format!("Could not read {src}: {e}"))?
            };
            return parse_index(&text);
        }
    }
    let cache = game.join(MOD_BROWSER_DIR).join(INDEX_CACHE);
    let fresh = std::fs::metadata(&cache)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < INDEX_MAX_AGE);
    if fresh {
        if let Some(index) = std::fs::read_to_string(&cache)
            .ok()
            .and_then(|t| parse_index(&t).ok())
        {
            return Ok(index);
        }
    }
    match fetch_bytes(state, INDEX_URL, MAX_INDEX_BYTES).await {
        Ok(bytes) => {
            let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
            let index = parse_index(&text)?;
            let _ = write_atomic(&cache, text.as_bytes());
            Ok(index)
        }
        Err(e) => match std::fs::read_to_string(&cache)
            .ok()
            .and_then(|t| parse_index(&t).ok())
        {
            Some(index) => Ok(index),
            None => Err(format!("Could not reach Horizon's registry: {e}")),
        },
    }
}

#[derive(Debug, Clone)]
struct MrFile {
    name: String,
    url: String,
    size: u64,
    sha512: String,
}

#[derive(Debug, Clone)]
struct MrVer {
    version: String,
    game_versions: Vec<String>,
    file: MrFile,
}

/// Modrinth's version list (`/project/{id}/version`), keeping the primary file and its SHA-512.
fn parse_modrinth_versions(json: &Value) -> Vec<MrVer> {
    let strings = |v: Option<&Value>| -> Vec<String> {
        v.and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    json.as_array()
        .map(|versions| {
            versions
                .iter()
                .filter_map(|v| {
                    let version = v.get("version_number")?.as_str()?.to_string();
                    let files = v.get("files")?.as_array()?;
                    let f = files
                        .iter()
                        .find(|f| f.get("primary").and_then(Value::as_bool).unwrap_or(false))
                        .or_else(|| files.first())?;
                    Some(MrVer {
                        version,
                        game_versions: strings(v.get("game_versions")),
                        file: MrFile {
                            name: f.get("filename")?.as_str()?.to_string(),
                            url: f.get("url")?.as_str()?.to_string(),
                            size: f.get("size").and_then(Value::as_u64).unwrap_or(0),
                            sha512: f
                                .get("hashes")
                                .and_then(|h| h.get("sha512"))
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                        },
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Modrinth's version list for `["<game>"]`, percent-encoded. Version ids are
/// only letters, digits, `.`, `_` and `-` (checked where they are read).
fn modrinth_versions_url(project: &str, game: &str) -> String {
    format!("{MODRINTH_BASE}/project/{project}/version?game_versions=%5B%22{game}%22%5D")
}

async fn modrinth_versions(
    state: &AppState,
    project: &str,
    game: &str,
) -> Result<Vec<MrVer>, String> {
    let url = modrinth_versions_url(project, game);
    let json: Value = serde_json::from_slice(&fetch_bytes(state, &url, 4 * 1024 * 1024).await?)
        .map_err(|e| e.to_string())?;
    Ok(parse_modrinth_versions(&json))
}

/// What an install will download and check.
struct Candidate {
    name: String,
    version: String,
    file_name: String,
    url: String,
    size: u64,
    algo: &'static str,
    checksum: String,
    /// The minisign public key and signature the registry lists, when it lists both.
    signature: Option<(String, String)>,
    signed: bool,
}

/// Decides how a registry file is trusted from what the registry lists. Both
/// the key and the signature must be there, or neither: one alone is refused.
fn signature_plan(
    key: Option<&String>,
    signature: Option<&String>,
) -> Result<Option<(String, String)>, String> {
    match (key, signature) {
        (Some(k), Some(s)) => Ok(Some((k.clone(), s.clone()))),
        (None, None) => Ok(None),
        _ => Err(
            "The registry lists only half of this file's signature, so it was not installed."
                .into(),
        ),
    }
}

/// Checks `bytes` against a minisign public key and signature from the
/// registry. `key` may be the bare key line or a whole `.pub` file, and
/// `signature` the text of a `.minisig` file.
pub fn verify_signature(key: &str, signature: &str, bytes: &[u8]) -> Result<(), String> {
    let key_line = key
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("untrusted comment"))
        .unwrap_or("");
    let public = minisign_verify::PublicKey::from_base64(key_line)
        .map_err(|e| format!("The registry's signing key can't be read: {e}"))?;
    let sig = minisign_verify::Signature::decode(signature)
        .map_err(|e| format!("The registry's signature for this file can't be read: {e}"))?;
    public
        .verify(bytes, &sig, true)
        .map_err(|_| "The file's signature doesn't match the registry's signing key, so it was not installed.".to_string())
}

fn check_size(size: u64) -> Result<(), String> {
    if size > MAX_FILE_BYTES {
        return Err("The file is larger than Horizon allows.".into());
    }
    Ok(())
}

async fn registry_candidate(
    state: &AppState,
    game: &Path,
    kind: Kind,
    id: &str,
    mc: &str,
) -> Result<Candidate, String> {
    let index = load_index(state, game).await?;
    let p = index
        .projects
        .iter()
        .find(|p| p.id == id && p.kind == kind.key())
        .ok_or("That project isn't in Horizon's registry.")?;
    if let Some(reason) = revocation(&index, &p.id, None) {
        return Err(format!(
            "Horizon's registry took {} down: {reason}. Nothing was installed.",
            p.name
        ));
    }
    let version = p
        .versions
        .iter()
        .find(|v| v.game == mc && v.file.is_some())
        .ok_or_else(|| format!("No version of {} is made for {mc}.", p.name))?;
    let Some(file) = version.file.as_ref() else {
        return Err(format!(
            "No file is listed for {} {}.",
            p.name, version.version
        ));
    };
    if let Some(reason) = revocation(&index, &p.id, Some(&file.sha256)) {
        return Err(format!(
            "Horizon's registry took this file down: {reason}. Nothing was installed."
        ));
    }
    if !registry_url_ok(&file.url, &file.name) {
        return Err(
            "The registry's address for this file isn't one Horizon serves; nothing was installed."
                .into(),
        );
    }
    let file_name = safe_file_name(&file.name, kind.ext())?;
    check_size(file.size)?;
    let signature = signature_plan(p.key.as_ref(), file.signature.as_ref())?;
    Ok(Candidate {
        name: if p.name.trim().is_empty() {
            p.id.clone()
        } else {
            p.name.clone()
        },
        version: version.version.clone(),
        file_name,
        url: file.url.clone(),
        size: file.size,
        algo: "sha256",
        checksum: file.sha256.to_lowercase(),
        signed: signature.is_some(),
        signature,
    })
}

/// The CurseForge key: the one saved in Settings, else the one a release build carries.
fn curseforge_key() -> Result<String, String> {
    let saved = gl_settings::load()
        .map(|s| s.curse_forge_api_key)
        .unwrap_or_default();
    let key = if saved.trim().is_empty() {
        option_env!("GLACIER_CURSEFORGE_API_KEY")
            .unwrap_or("")
            .to_string()
    } else {
        saved
    };
    if key.trim().is_empty() {
        return Err("No CurseForge API key set in Settings.".into());
    }
    Ok(key)
}

fn curseforge_hit(addon: &CfAddon, game: &str) -> Hit {
    Hit {
        source: "curseforge".into(),
        project: addon.id.to_string(),
        name: addon.name.clone(),
        summary: addon.summary.clone(),
        author: addon.author_name.clone(),
        icon: addon.thumbnail_url.clone(),
        downloads: Some(addon.download_count.max(0) as u64),
        updated: None,
        categories: if addon.category_name.is_empty() {
            Vec::new()
        } else {
            vec![addon.category_name.clone()]
        },
        tags: Vec::new(),
        license: String::new(),
        page_url: "https://www.curseforge.com/minecraft/texture-packs".into(),
        version: None,
        game: Some(game.to_string()),
        installable: true,
        reason: None,
        official: false,
        signed: false,
        runs: true,
    }
}

/// The newest CurseForge file made for this Minecraft version. CurseForge must
/// list a SHA-1 for it, or nothing is installed: the download can't be checked otherwise.
async fn curseforge_candidate(
    state: &AppState,
    project: &str,
    name: &str,
    game: &str,
) -> Result<Candidate, String> {
    let mod_id: i32 = project
        .parse()
        .map_err(|_| "That project id isn't valid.".to_string())?;
    let client = CurseForgeClient::new(state.http.clone(), curseforge_key()?);
    let file = client
        .get_files(mod_id, None)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|f| f.game_versions.iter().any(|g| g == game))
        .ok_or_else(|| {
            format!(
                "CurseForge has no file for Minecraft {game} for this pack, so nothing was installed."
            )
        })?;
    if file.sha1.trim().is_empty() {
        return Err("CurseForge lists no checksum for this file, so nothing was installed.".into());
    }
    let size = u64::try_from(file.file_length).unwrap_or(0);
    check_size(size)?;
    let file_name = safe_file_name(&file.file_name, Kind::ResourcePack.ext())?;
    Ok(Candidate {
        name: if name.trim().is_empty() {
            file.display_name.clone()
        } else {
            name.to_string()
        },
        version: file.display_name.clone(),
        file_name,
        url: file.download_url.clone(),
        size,
        algo: "sha1",
        checksum: file.sha1.to_lowercase(),
        signature: None,
        signed: false,
    })
}

async fn modrinth_candidate(
    state: &AppState,
    kind: Kind,
    project: &str,
    name: &str,
    game: &str,
) -> Result<Candidate, String> {
    let v = modrinth_versions(state, project, game)
        .await?
        .into_iter()
        .find(|v| v.game_versions.iter().any(|g| g == game))
        .ok_or_else(|| format!("Modrinth has no version made for {game}."))?;
    let file = v.file;
    if !file.url.starts_with(MODRINTH_CDN) {
        return Err(
            "Modrinth's address for this file isn't its file server; nothing was installed.".into(),
        );
    }
    if file.sha512.is_empty() {
        return Err("Modrinth lists no SHA-512 for this file, so nothing was installed.".into());
    }
    let file_name = safe_file_name(&file.name, kind.ext())?;
    check_size(file.size)?;
    Ok(Candidate {
        name: if name.trim().is_empty() {
            file_name.clone()
        } else {
            name.trim().to_string()
        },
        version: v.version,
        file_name,
        url: file.url,
        size: file.size,
        algo: "sha512",
        checksum: file.sha512.to_lowercase(),
        signature: None,
        signed: false,
    })
}

/// The registry file a modpack's entry pins: the version with that SHA-256,
/// and not taken down. Anything else refuses the whole pack.
fn pinned_mod<'a>(
    index: &'a Index,
    entry: &PackMod,
) -> Result<(&'a Project, &'a VersionFile), String> {
    if let Some(reason) = revocation(index, &entry.id, Some(&entry.sha256)) {
        return Err(format!(
            "Horizon's registry took {} down: {reason}. The modpack was not installed.",
            entry.id
        ));
    }
    let project = index
        .projects
        .iter()
        .find(|p| p.id == entry.id && p.kind == Kind::Mod.key())
        .ok_or_else(|| {
            format!(
                "{} isn't in Horizon's registry, so the modpack was not installed.",
                entry.id
            )
        })?;
    let file = project
        .versions
        .iter()
        .filter(|v| v.version == entry.version)
        .filter_map(|v| v.file.as_ref())
        .find(|f| f.sha256.eq_ignore_ascii_case(&entry.sha256))
        .ok_or_else(|| {
            format!(
                "The registry has no {} {} with the checksum the modpack lists, so the modpack was not installed.",
                entry.id, entry.version
            )
        })?;
    Ok((project, file))
}

/// Installs a registry modpack as a Horizon instance. The pack and every mod it
/// pins are downloaded and checked first; only when all of them pass is the
/// instance made and the files written.
async fn install_modpack(
    state: &AppState,
    game: &Path,
    project_id: &str,
) -> Result<Installed, String> {
    let mut records = load_records(game)?;
    if records
        .iter()
        .any(|r| same_pack(r, Kind::Modpack, "horizon", project_id, None))
    {
        return Err(format!(
            "{project_id} is already installed. Remove it from the Modpacks list first."
        ));
    }
    let index = load_index(state, game).await?;
    let mc = horizon_instances::active_game_version(state)?;
    let candidate = registry_candidate(state, game, Kind::Modpack, project_id, &mc).await?;
    let bytes = download(state, &candidate.url, candidate.size).await?;
    if !checksum_matches(candidate.algo, &bytes, &candidate.checksum) {
        return Err("The downloaded modpack doesn't match the checksum its source lists, so it was not installed.".into());
    }
    if let Some((key, signature)) = &candidate.signature {
        verify_signature(key, signature, &bytes)?;
    }
    let pack = horizon_modpacks::open_pack(&bytes, &mc)?;

    let mut mods = Vec::with_capacity(pack.manifest.mods.len());
    for entry in &pack.manifest.mods {
        let (project, file) = pinned_mod(&index, entry)?;
        let body = download(state, &file.url, file.size).await?;
        if !checksum_matches("sha256", &body, &file.sha256.to_lowercase()) {
            return Err(format!(
                "{} doesn't match the checksum the registry lists, so the modpack was not installed.",
                entry.id
            ));
        }
        if let Some(key) = &project.key {
            let signature = file.signature.as_deref().ok_or_else(|| {
                format!("{} is signed by its author but has no signature in the registry, so the modpack was not installed.", entry.id)
            })?;
            verify_signature(key, signature, &body)?;
        }
        horizon_modpacks::check_mod_file(&body, &entry.id, &entry.version)?;
        mods.push((entry.clone(), body));
    }

    let (instance_id, folder) = horizon_instances::add_pack_instance(state, &pack.manifest.name)?;
    if let Err(e) = horizon_modpacks::write_pack(&folder, &pack, &mods) {
        let _ = horizon_instances::forget_pack_instance(state, &instance_id);
        return Err(format!(
            "The modpack could not be written, so it was removed again: {e}"
        ));
    }
    let record = Installed {
        kind: Kind::Modpack.key().into(),
        source: "horizon".into(),
        project: project_id.into(),
        name: pack.manifest.name.clone(),
        version: pack.manifest.version.clone(),
        file: candidate.file_name,
        target: format!("instances/{instance_id}"),
        checksum_algo: candidate.algo.into(),
        checksum: candidate.checksum,
        world: None,
        signed: candidate.signed,
        installed_at: now_secs(),
    };
    records.push(record.clone());
    save_records(game, &records)?;
    Ok(record)
}

async fn download(state: &AppState, url: &str, expected_size: u64) -> Result<Vec<u8>, String> {
    let bytes = fetch_bytes(state, url, MAX_FILE_BYTES).await?;
    if expected_size > 0 && bytes.len() as u64 != expected_size {
        return Err(
            "The download's size isn't the one the source lists; nothing was installed.".into(),
        );
    }
    Ok(bytes)
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

/// Searches Horizon's registry (with its categories and tags as filters) or Modrinth.
// ---------------------------------------------------------------------------
// "Does this Java mod work on Horizon?"
//
// Horizon is written in Rust and does not load Java jars by itself (its docs
// mention a separate, optional Java bridge). What the registry can
// tell is whether a project says, in its description, that it ports the mod:
// "port of [Name](upstream address)". Anything vaguer is not counted.
// ---------------------------------------------------------------------------

#[derive(Serialize, Debug, PartialEq)]
pub struct Replacement {
    pub id: String,
    pub name: String,
}

#[derive(Serialize, Debug)]
pub struct JavaModCheck {
    pub name: String,
    pub id: String,
    /// `works`, `replaced`, `no` or `unknown`. Nothing gives `works` today.
    pub verdict: &'static str,
    pub reason: String,
    pub replacement: Option<Replacement>,
}

/// Letters and digits only, lower-cased: `Block-Meter` and `Block Meter` match.
fn match_key(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The names of the mods a description says it ports: the linked name and the
/// last part of the link.
fn ported_names(description: &str) -> Vec<String> {
    // ASCII lower-casing keeps byte positions the same as in `description`.
    let lower = description.to_ascii_lowercase();
    let mut out = Vec::new();
    for lead in ["port of [", "translation of ["] {
        for (at, _) in lower.match_indices(lead) {
            let before = &lower[..at];
            // "support of", "export of", "not a port of".
            if before.ends_with(|c: char| c.is_ascii_alphabetic())
                || before.ends_with("not a ")
                || before.ends_with("not ")
            {
                continue;
            }
            let Some((name, after)) = description[at + lead.len()..].split_once("](") else {
                continue;
            };
            let Some((url, _)) = after.split_once(')') else {
                continue;
            };
            let url = url.split(['?', '#']).next().unwrap_or(url);
            let url = url.split("/tree/").next().unwrap_or(url);
            let url = url.split("/releases").next().unwrap_or(url);
            let slug = url.trim_end_matches('/').rsplit('/').next().unwrap_or("");
            out.push(match_key(name));
            out.push(match_key(slug.trim_end_matches(".git")));
        }
    }
    out
}

/// Projects that say they port the Java mod with this id or display name and
/// have not been removed. Each comes with whether it has a file for `game`.
fn java_ports<'a>(index: &'a Index, id: &str, name: &str, game: &str) -> Vec<(&'a Project, bool)> {
    let keys: Vec<String> = [match_key(id), match_key(name)]
        .into_iter()
        .filter(|k| k.chars().count() > 1)
        .collect();
    index
        .projects
        .iter()
        .filter(|p| p.kind == "mod" || p.kind == "native-mod")
        .filter(|p| revocation(index, &p.id, None).is_none())
        .filter(|p| {
            ported_names(&p.description)
                .iter()
                .any(|n| keys.contains(n))
        })
        .map(|p| {
            let fits = p.versions.iter().any(|v| {
                (game.is_empty() || v.game == game)
                    && v.file
                        .as_ref()
                        .is_some_and(|f| revocation(index, &p.id, Some(&f.sha256)).is_none())
            });
            (p, fits)
        })
        .collect()
}

/// The answer for one mod; `index` is the registry, or why it can't be read.
fn java_mod_verdict(index: Result<&Index, &str>, id: &str, name: &str, game: &str) -> JavaModCheck {
    let answer = |verdict, reason: String, replacement| JavaModCheck {
        name: name.to_string(),
        id: id.to_string(),
        verdict,
        reason,
        replacement,
    };
    if id.is_empty() {
        return answer(
            "unknown",
            "Glacier couldn't read a mod id in this file, so it may not be a Fabric, Quilt or Forge mod."
                .into(),
            None,
        );
    }
    let index = match index {
        Ok(index) => index,
        Err(e) => {
            return answer(
                "unknown",
                format!("Horizon doesn't load Java files by itself, and Glacier couldn't look for a port: {e}"),
                None,
            )
        }
    };
    let found = java_ports(index, id, name, game);
    let fitting: Vec<&Project> = found.iter().filter(|(_, f)| *f).map(|(p, _)| *p).collect();
    match fitting.as_slice() {
        [port] => answer(
            "replaced",
            "Horizon doesn't load Java files by itself, but its registry lists a port. A port is a separate mod and may not do everything the original does, so read its description at playhorizon.dev/mods first.".into(),
            Some(Replacement {
                id: port.id.clone(),
                name: port.name.clone(),
            }),
        ),
        [] => match found.first() {
            Some((port, _)) => answer(
                "no",
                format!("Horizon doesn't load Java files by itself. A port called {} exists, but not for Minecraft {game}.", port.name),
                None,
            ),
            None => answer(
                "no",
                "Horizon doesn't load Java files by itself, and no project in its registry says it ports this one. Horizon's docs mention a separate, optional Java bridge, which Glacier doesn't set up.".into(),
                None,
            ),
        },
        several => answer(
            "unknown",
            format!(
                "Horizon doesn't load Java files by itself. More than one project says it ports this mod: {}.",
                several.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")
            ),
            None,
        ),
    }
}

#[tauri::command]
pub async fn horizon_check_java_mod(
    state: State<'_, AppState>,
    path: String,
) -> Result<JavaModCheck, String> {
    let jar = PathBuf::from(&path);
    let lower = path.to_ascii_lowercase();
    if !(lower.ends_with(".jar") || lower.ends_with(".jar.disabled")) || !jar.is_file() {
        return Err("Couldn't check the mod: choose a .jar file.".into());
    }
    let info = tokio::task::spawn_blocking(move || gl_java::mod_analyzer::analyze(&[jar]))
        .await
        .map_err(|e| format!("Couldn't read the mod: {e}"))?
        .mods
        .into_iter()
        .next()
        .ok_or_else(|| "Couldn't read the mod.".to_string())?;
    let game = horizon_game_dir(&state);
    let mc = horizon_instances::active_game_version(&state).unwrap_or_default();
    let index = load_index(&state, &game).await;
    Ok(java_mod_verdict(
        index.as_ref().map_err(String::as_str),
        &info.mod_id,
        &info.name,
        &mc,
    ))
}

#[tauri::command]
pub async fn horizon_registry_search(
    state: State<'_, AppState>,
    args: SearchArgs,
) -> Result<SearchResult, String> {
    let kind = Kind::parse(&args.kind)?;
    let source = args.source.trim().to_string();
    if !kind.allows_source(&source) {
        return Err(format!(
            "{} packs can't be searched on {source}.",
            kind.key()
        ));
    }
    let mc = horizon_instances::active_game_version(&state)?;
    if let (Some(facet), "modrinth") = (kind.modrinth_facet(), source.as_str()) {
        let filters = SearchFilters {
            game_version: mc.clone(),
            sort: "downloads".to_string(),
            ..SearchFilters::default()
        };
        let found = ModrinthClient::new(state.http.clone())
            .search_filtered(&args.query, facet, &filters, 40, 0)
            .await
            .map_err(|e| e.to_string())?;
        return Ok(SearchResult {
            source,
            kind: kind.key().into(),
            results: found
                .projects
                .iter()
                .map(|p| modrinth_hit(p, facet, &mc))
                .collect(),
            categories: Vec::new(),
            tags: Vec::new(),
            index_generated: None,
        });
    }
    if source == "curseforge" {
        let client = CurseForgeClient::new(state.http.clone(), curseforge_key()?);
        let found = client
            .search(
                JAVA_GAME_ID,
                Some(JAVA_CLASS_RESOURCE_PACKS),
                &args.query,
                40,
                0,
                None,
            )
            .await
            .map_err(|e| e.to_string())?;
        return Ok(SearchResult {
            source,
            kind: kind.key().into(),
            results: found
                .addons
                .iter()
                .map(|a| curseforge_hit(a, &mc))
                .collect(),
            categories: Vec::new(),
            tags: Vec::new(),
            index_generated: None,
        });
    }
    let game = horizon_game_dir(&state);
    let index = load_index(&state, &game).await?;
    let hits: Vec<Hit> = index
        .projects
        .iter()
        .filter(|p| p.kind == kind.key() && hc::valid_id(&p.id))
        .map(|p| registry_hit(&index, p, kind, &mc))
        .collect();
    Ok(SearchResult {
        source,
        kind: kind.key().into(),
        results: filter_hits(
            hits,
            &args.query,
            &args.categories,
            &args.tags,
            args.show_all,
        ),
        categories: kind.categories().iter().map(|c| c.to_string()).collect(),
        tags: top_tags(&index, kind),
        index_generated: index.generated.clone(),
    })
}

#[derive(Deserialize, Debug)]
pub struct InstallArgs {
    pub kind: String,
    pub source: String,
    pub project: String,
    /// The display name, kept in the record (Modrinth results only carry it from the search).
    #[serde(default)]
    pub name: String,
    /// Required for data packs: the world folder under `saves/`.
    #[serde(default)]
    pub world: Option<String>,
}

/// Downloads the newest version that runs, checks it, and puts it in the game folder.
/// Installing a version of a pack already installed replaces its file.
#[tauri::command]
pub async fn horizon_registry_install(
    state: State<'_, AppState>,
    args: InstallArgs,
) -> Result<Installed, String> {
    let kind = Kind::parse(&args.kind)?;
    let source = args.source.trim().to_string();
    if !kind.allows_source(&source) {
        return Err(format!("{} packs can't come from {source}.", kind.key()));
    }
    if !valid_project_id(&source, &args.project) {
        return Err("That project id isn't valid.".into());
    }
    ensure_horizon_stopped(&state)?;
    let game = horizon_game_dir(&state);
    if kind == Kind::Modpack {
        if source != "horizon" {
            return Err("Modrinth modpacks aren't installed from here. Import the .mrpack from Instances instead.".into());
        }
        return install_modpack(&state, &game, &args.project).await;
    }
    let world = if kind == Kind::DataPack {
        Some(check_world(&game, args.world.as_deref().unwrap_or(""))?)
    } else {
        None
    };
    let mc = horizon_instances::active_game_version(&state)?;
    let candidate = match source.as_str() {
        "horizon" => registry_candidate(&state, &game, kind, &args.project, &mc).await?,
        "curseforge" => curseforge_candidate(&state, &args.project, &args.name, &mc).await?,
        _ => modrinth_candidate(&state, kind, &args.project, &args.name, &mc).await?,
    };
    let target = target_rel(kind, &args.project, &candidate.file_name, world.as_deref())?;
    let path = record_path(&game, &target)?;

    let mut records = load_records(&game)?;
    let previous = records
        .iter()
        .position(|r| same_pack(r, kind, &source, &args.project, world.as_deref()));
    if records
        .iter()
        .enumerate()
        .any(|(i, r)| r.target == target && Some(i) != previous)
    {
        return Err(format!(
            "{target} belongs to another installed pack. Nothing was changed."
        ));
    }
    let owned = previous.is_some_and(|i| records[i].target == target);
    if path.exists() && !owned {
        return Err(format!(
            "{target} is already there and wasn't installed by the browser. Nothing was changed."
        ));
    }

    let bytes = download(&state, &candidate.url, candidate.size).await?;
    if !checksum_matches(candidate.algo, &bytes, &candidate.checksum) {
        return Err(format!(
            "The downloaded {} doesn't match the {} checksum its source lists, so it was not installed.",
            candidate.file_name,
            candidate.algo.to_uppercase()
        ));
    }
    if let Some((key, signature)) = &candidate.signature {
        verify_signature(key, signature, &bytes)?;
    }

    write_atomic(&path, &bytes)?;
    if kind == Kind::Mod {
        set_mod_switch(&game, &args.project, true)?;
    }
    if let Some(i) = previous {
        let old = records.remove(i);
        if old.target != target {
            if let Ok(old_path) = record_path(&game, &old.target) {
                let _ = std::fs::remove_file(old_path);
            }
        }
    }
    let record = Installed {
        kind: kind.key().into(),
        source: source.clone(),
        project: args.project.clone(),
        name: candidate.name,
        version: candidate.version,
        file: candidate.file_name,
        target,
        checksum_algo: candidate.algo.into(),
        checksum: candidate.checksum,
        world,
        signed: candidate.signed,
        installed_at: now_secs(),
    };
    records.push(record.clone());
    save_records(&game, &records)?;
    Ok(record)
}

fn registry_latest(index: &Index, kind: &str, id: &str, game: &str) -> Option<String> {
    index
        .projects
        .iter()
        .find(|p| p.id == id && p.kind == kind)
        .and_then(|p| {
            p.versions
                .iter()
                .find(|v| v.game == game && v.file.is_some())
        })
        .map(|v| v.version.clone())
}

/// The packs installed through the browser (data packs live in a world and are not listed), each with the newest version found.
#[tauri::command]
pub async fn horizon_registry_installed(
    state: State<'_, AppState>,
) -> Result<Vec<InstalledView>, String> {
    let game = horizon_game_dir(&state);
    let records: Vec<Installed> = load_records(&game)?
        .into_iter()
        .filter(|r| r.kind != Kind::DataPack.key())
        .collect();
    let index = if records.iter().any(|r| r.source == "horizon") {
        load_index(&state, &game).await.ok()
    } else {
        None
    };
    // The list still shows when the version can't be read; it just offers no updates.
    let mc = horizon_instances::active_game_version(&state).unwrap_or_default();
    let mut out = Vec::with_capacity(records.len());
    for rec in records {
        let latest = if rec.source == "horizon" {
            index
                .as_ref()
                .and_then(|i| registry_latest(i, &rec.kind, &rec.project, &mc))
        } else if rec.source == "modrinth" && !mc.is_empty() {
            modrinth_versions(&state, &rec.project, &mc)
                .await
                .ok()
                .and_then(|vs| {
                    vs.into_iter()
                        .find(|v| v.game_versions.contains(&mc))
                        .map(|v| v.version)
                })
        } else {
            None
        };
        let update_available = latest.as_ref().is_some_and(|l| *l != rec.version);
        out.push(InstalledView {
            pack: rec,
            latest,
            update_available,
        });
    }
    Ok(out)
}

#[derive(Deserialize, Debug)]
pub struct RemoveArgs {
    pub kind: String,
    pub source: String,
    pub project: String,
    #[serde(default)]
    pub world: Option<String>,
}

/// Deletes an installed pack's file and its record. A content mod is also switched off in `horizon-mods.txt`.
#[tauri::command]
pub async fn horizon_registry_remove(
    state: State<'_, AppState>,
    args: RemoveArgs,
) -> Result<(), String> {
    let kind = Kind::parse(&args.kind)?;
    ensure_horizon_stopped(&state)?;
    let game = horizon_game_dir(&state);
    let world = args.world.as_deref().filter(|w| !w.is_empty());
    let mut records = load_records(&game)?;
    let i = records
        .iter()
        .position(|r| same_pack(r, kind, &args.source, &args.project, world))
        .ok_or("That pack isn't installed.")?;
    let rec = records.remove(i);
    if kind == Kind::Modpack {
        // The pack's instance leaves the list; its folder and worlds are kept.
        horizon_instances::forget_pack_instance(
            &state,
            rec.target.strip_prefix("instances/").unwrap_or(""),
        )?;
        return save_records(&game, &records);
    }
    let path = record_path(&game, &rec.target)?;
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("Could not remove {}: {e}", rec.target)),
    }
    if kind == Kind::Mod {
        set_mod_switch(&game, &rec.project, false)?;
    }
    save_records(&game, &records)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
      "schema": 1,
      "generated": "2026-11-01T00:00:00Z",
      "projects": [
        {
          "id": "coords_hud", "kind": "mod", "name": "Coordinates HUD", "summary": "A HUD.",
          "authors": ["Horizon"], "license": "MIT", "source": "https://github.com/horizon-rust/coords-hud",
          "icon": "https://example.com/i.png", "downloads": 1234, "updated": "2026-10-24",
          "categories": ["utility"], "tags": ["hud", "coordinates"], "unknown_field": true,
          "versions": [
            {"version": "0.2.0", "game": "26.3", "published": "2026-10-24",
             "file": {"name": "coords_hud-0.2.0.hmod", "url": "https://github.com/horizon-rust/horizon-mods/releases/download/coords_hud-0.2.0/coords_hud-0.2.0.hmod", "size": 438, "sha256": "ABCDEF0000000000000000000000000000000000000000000000000000000000"}},
            {"version": "0.1.0", "game": "1.21.1", "file": {"name": "coords_hud-0.1.0.hmod", "url": "https://github.com/a/b/releases/download/t/coords_hud-0.1.0.hmod", "size": 1, "sha256": "00"}}
          ]
        },
        {
          "id": "old_pack", "kind": "resourcepack", "name": "Old Pack", "authors": ["Someone"],
          "source": "https://github.com/someone/old", "categories": ["16x"], "tags": [],
          "versions": [{"version": "1.0", "game": "1.21", "file": {"name": "old.zip", "url": "https://github.com/someone/old/releases/download/1.0/old.zip", "size": 1, "sha256": "11"}}]
        }
      ],
      "revoked": [{"id": "bad_mod", "reason": "Bad things."}, {"id": "coords_hud", "sha256": "0000", "reason": "Old build."}]
    }"#;

    #[test]
    fn horizon_registry_parses_index_and_ignores_unknown_fields() {
        let index = parse_index(SAMPLE).expect("sample index parses");
        assert_eq!(index.projects.len(), 2);
        let hud = &index.projects[0];
        assert_eq!(hud.name, "Coordinates HUD");
        assert_eq!(hud.downloads, Some(1234));
        assert_eq!(hud.versions[0].file.as_ref().unwrap().size, 438);
        assert_eq!(index.revoked.len(), 2);
    }

    #[test]
    fn horizon_registry_refuses_newer_schema() {
        let err = parse_index(r#"{"schema": 2, "projects": []}"#).unwrap_err();
        assert!(err.contains("update Horizon"), "{err}");
        assert!(parse_index(r#"{"projects": []}"#).is_err());
    }

    #[test]
    fn horizon_registry_hit_prefers_game_version_and_respects_revocation() {
        let index = parse_index(SAMPLE).unwrap();
        let hud = registry_hit(&index, &index.projects[0], Kind::Mod, "26.3");
        assert!(
            hud.installable,
            "a 26.3 version exists and the sample revocation is for another hash"
        );
        assert_eq!(hud.version.as_deref(), Some("0.2.0"));
        assert!(hud.official);

        let old = registry_hit(&index, &index.projects[1], Kind::ResourcePack, "26.3");
        assert!(!old.installable);
        assert!(!old.runs);
        assert!(old.reason.unwrap().contains("26.3"));
    }

    #[test]
    fn horizon_registry_offers_what_fits_the_builds_game_version() {
        let index = parse_index(SAMPLE).unwrap();
        let newer = registry_hit(&index, &index.projects[0], Kind::Mod, "26.4.1");
        assert!(!newer.installable);
        assert!(newer.reason.unwrap().contains("26.4.1"));
        assert!(modrinth_versions_url("abc", "26.4.1")
            .ends_with("/project/abc/version?game_versions=%5B%2226.4.1%22%5D"));
    }

    #[test]
    fn horizon_registry_filters_by_words_categories_and_running() {
        let index = parse_index(SAMPLE).unwrap();
        let hits: Vec<Hit> = index
            .projects
            .iter()
            .filter(|p| p.kind == "resourcepack" || p.kind == "mod")
            .map(|p| registry_hit(&index, p, Kind::Mod, "26.3"))
            .collect();
        let by_default = filter_hits(hits.clone(), "", &[], &[], false);
        assert_eq!(by_default.len(), 1);
        assert_eq!(by_default[0].project, "coords_hud");

        let all = filter_hits(hits.clone(), "", &[], &[], true);
        assert_eq!(all.len(), 2);

        let by_word = filter_hits(hits.clone(), "COORD hud", &[], &[], true);
        assert_eq!(by_word.len(), 1);
        let by_tag = filter_hits(hits.clone(), "", &[], &["coordinates".into()], true);
        assert_eq!(by_tag.len(), 1);
        let none = filter_hits(hits.clone(), "", &["magic".into()], &[], true);
        assert!(none.is_empty());
        let by_category = filter_hits(hits, "", &["utility".into()], &[], true);
        assert_eq!(by_category.len(), 1);
    }

    #[test]
    fn horizon_registry_top_tags_counts_most_used_first() {
        let index = parse_index(SAMPLE).unwrap();
        assert_eq!(
            top_tags(&index, Kind::Mod),
            vec!["coordinates".to_string(), "hud".to_string()]
        );
    }

    #[test]
    fn horizon_registry_checksum_matches_known_vectors() {
        // SHA-256 and SHA-512 of "abc".
        let abc = b"abc";
        assert!(checksum_matches(
            "sha256",
            abc,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        ));
        assert!(checksum_matches(
            "sha256",
            abc,
            "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"
        ));
        assert!(checksum_matches(
            "sha512",
            abc,
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
        ));
        assert!(!checksum_matches(
            "sha256",
            b"abd",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        ));
        assert!(!checksum_matches("sha256", abc, ""));
        assert!(checksum_matches(
            "sha1",
            abc,
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        ));
    }

    #[test]
    fn horizon_registry_safe_file_names() {
        assert_eq!(
            safe_file_name("Faithful 32x.zip", "zip").unwrap(),
            "Faithful 32x.zip"
        );
        assert_eq!(
            safe_file_name("coords_hud-0.2.0.HMOD", "hmod").unwrap(),
            "coords_hud-0.2.0.HMOD"
        );
        for bad in [
            "../x.zip",
            "a/b.zip",
            "a\\b.zip",
            ".hidden.zip",
            "a:b.zip",
            "CON.zip",
            "x.hmod",
            ".zip",
            "",
            "bad\u{0}.zip",
        ] {
            assert!(
                safe_file_name(bad, "zip").is_err(),
                "{bad} should be refused"
            );
        }
    }

    #[test]
    fn horizon_registry_accepts_only_release_asset_addresses() {
        assert!(registry_url_ok(
            "https://github.com/horizon-rust/horizon-mods/releases/download/coords_hud-0.2.0/coords_hud-0.2.0.hmod",
            "coords_hud-0.2.0.hmod"
        ));
        assert!(!registry_url_ok(
            "http://github.com/a/b/releases/download/t/f.zip",
            "f.zip"
        ));
        assert!(!registry_url_ok(
            "https://evil.example/a/b/releases/download/t/f.zip",
            "f.zip"
        ));
        assert!(!registry_url_ok(
            "https://github.com/a/b/releases/download/t/other.zip",
            "f.zip"
        ));
        assert!(!registry_url_ok(
            "https://github.com/a/b/tree/main/f.zip",
            "f.zip"
        ));
        assert!(!registry_url_ok(
            "https://github.com/a/../releases/download/t/f.zip",
            "f.zip"
        ));
    }

    #[test]
    fn horizon_registry_parses_modrinth_versions_with_sha512() {
        let json: Value = serde_json::from_str(
            r#"[
              {"version_number": "2.0", "game_versions": ["26.3"], "files": [
                {"filename": "extra.zip", "url": "https://cdn.modrinth.com/data/x/extra.zip", "size": 5, "primary": false, "hashes": {"sha1": "aa", "sha512": "bb"}},
                {"filename": "pack.zip", "url": "https://cdn.modrinth.com/data/x/pack.zip", "size": 9, "primary": true, "hashes": {"sha1": "cc", "sha512": "DD"}}
              ]},
              {"version_number": "1.0", "game_versions": ["1.21"], "files": []}
            ]"#,
        )
        .unwrap();
        let versions = parse_modrinth_versions(&json);
        assert_eq!(versions.len(), 1, "a version with no files is skipped");
        assert_eq!(versions[0].version, "2.0");
        assert_eq!(versions[0].file.name, "pack.zip");
        assert_eq!(versions[0].file.size, 9);
        assert_eq!(versions[0].file.sha512, "DD");
        assert!(versions[0].game_versions.iter().any(|g| g == "26.3"));
    }

    #[test]
    fn horizon_registry_target_paths_and_worlds() {
        assert_eq!(
            target_rel(Kind::Mod, "coords_hud", "x.hmod", None).unwrap(),
            "horizon-mods/coords_hud.hmod"
        );
        assert_eq!(
            target_rel(Kind::Shader, "glow", "glow.hshader", None).unwrap(),
            "shaderpacks/glow.hshader"
        );
        assert_eq!(
            target_rel(Kind::ResourcePack, "p", "pack.zip", None).unwrap(),
            "resourcepacks/pack.zip"
        );
        assert_eq!(
            target_rel(Kind::DataPack, "p", "dp.zip", Some("World 1")).unwrap(),
            "saves/World 1/datapacks/dp.zip"
        );
        assert!(target_rel(Kind::DataPack, "p", "dp.zip", None).is_err());
        assert!(target_rel(Kind::Modpack, "p", "a.hpack", None).is_err());
        assert!(plain_name("World 1"));
        assert!(!plain_name("..\\evil"));
        assert!(!plain_name("../evil"));
        assert!(!plain_name(".hidden"));
    }

    #[test]
    fn horizon_registry_record_paths_stay_under_the_game_folder() {
        let game = Path::new("C:/game");
        assert!(record_path(game, "horizon-mods/a.hmod").is_ok());
        assert!(record_path(game, "../a.hmod").is_err());
        assert!(record_path(game, "/abs/a.hmod").is_err());
        assert!(record_path(game, "").is_err());
    }

    #[test]
    fn horizon_registry_records_round_trip() {
        let rec = Installed {
            kind: "mod".into(),
            source: "horizon".into(),
            project: "coords_hud".into(),
            name: "Coordinates HUD".into(),
            version: "0.2.0".into(),
            file: "coords_hud-0.2.0.hmod".into(),
            target: "horizon-mods/coords_hud.hmod".into(),
            checksum_algo: "sha256".into(),
            checksum: "ab".into(),
            world: None,
            signed: false,
            installed_at: 5,
        };
        let text = serde_json::to_string(&Records {
            installed: vec![rec.clone()],
            other: Default::default(),
        })
        .unwrap();
        let back = serde_json::from_str::<Records>(&text).unwrap().installed;
        assert_eq!(back, vec![rec.clone()]);

        // The Horizon launcher's own `entries` survive a Glacier save.
        let dir = std::env::temp_dir().join(format!("glacier-records-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(RECORDS_FILE), r#"{"entries":[{"title":"Zoom"}]}"#).unwrap();
        save_records(&dir, std::slice::from_ref(&rec)).unwrap();
        let saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join(RECORDS_FILE)).unwrap())
                .unwrap();
        assert_eq!(saved["entries"][0]["title"], "Zoom");
        assert_eq!(load_records(&dir).unwrap(), vec![rec]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod signature_tests {
    use super::*;

    #[test]
    fn a_signature_needs_both_key_and_signature() {
        let k = "RWQabc".to_string();
        let s = "untrusted comment: x".to_string();
        assert_eq!(signature_plan(None, None), Ok(None));
        assert_eq!(
            signature_plan(Some(&k), Some(&s)),
            Ok(Some((k.clone(), s.clone())))
        );
        assert!(signature_plan(Some(&k), None).is_err());
        assert!(signature_plan(None, Some(&s)).is_err());
    }

    #[test]
    fn a_bad_key_or_signature_is_refused_without_panicking() {
        assert!(verify_signature("not a key", "not a signature", b"data").is_err());
        assert!(verify_signature("", "", b"data").is_err());
    }
}

#[cfg(test)]
mod java_mod_tests {
    use super::*;

    fn index(projects: &[(&str, &str, &str)], revoked: &str) -> Index {
        let projects: Vec<Value> = projects
            .iter()
            .map(|(id, game, description)| {
                serde_json::json!({
                    "id": id, "kind": "native-mod", "name": id, "description": description,
                    "versions": [{"version": "1", "game": game,
                        "file": {"name": "a.hmod", "url": "", "size": 1, "sha256": "00"}}]
                })
            })
            .collect();
        let revoked: Value = serde_json::from_str(revoked).unwrap();
        parse_index(
            &serde_json::json!({"schema": 1, "projects": projects, "revoked": revoked}).to_string(),
        )
        .unwrap()
    }

    const PORT: &str =
        "A clean-room port of [Block Meter v23](https://github.com/a/BlockMeter/releases/tag/v23) by X.";

    fn verdict(index: &Index, id: &str, name: &str) -> JavaModCheck {
        java_mod_verdict(Ok(index), id, name, "26.3")
    }

    #[test]
    fn a_named_port_replaces_the_java_mod() {
        let i = index(&[("meter", "26.3", PORT)], "[]");
        let got = verdict(&i, "blockmeter", "Block Meter");
        assert_eq!(got.verdict, "replaced");
        assert_eq!(got.replacement.unwrap().id, "meter");
    }

    #[test]
    fn vague_mentions_are_not_ports() {
        for text in [
            "Inspired by [Block Meter](https://modrinth.com/mod/blockmeter).",
            "Not a port of [Block Meter](https://modrinth.com/mod/blockmeter).",
            "Adds support of [Block Meter](https://modrinth.com/mod/blockmeter).",
            "A port of Block Meter.",
        ] {
            let i = index(&[("blockmeter", "26.3", text)], "[]");
            assert_eq!(
                verdict(&i, "blockmeter", "Block Meter").verdict,
                "no",
                "{text}"
            );
        }
    }

    #[test]
    fn two_ports_another_version_or_a_removed_one_are_not_a_replacement() {
        let two = index(&[("a", "26.3", PORT), ("b", "26.3", PORT)], "[]");
        assert_eq!(verdict(&two, "blockmeter", "x").verdict, "unknown");
        let old = index(&[("a", "1.21", PORT)], "[]");
        let got = verdict(&old, "blockmeter", "x");
        assert_eq!(got.verdict, "no");
        assert!(got.reason.contains("not for Minecraft 26.3"));
        let gone = index(&[("a", "26.3", PORT)], r#"[{"id": "a", "reason": "r"}]"#);
        assert!(verdict(&gone, "blockmeter", "x").replacement.is_none());
    }

    #[test]
    fn no_id_or_no_registry_is_unknown() {
        let i = index(&[], "[]");
        assert_eq!(verdict(&i, "", "file").verdict, "unknown");
        assert_eq!(
            java_mod_verdict(Err("offline"), "a", "A", "26.3").verdict,
            "unknown"
        );
    }
}
