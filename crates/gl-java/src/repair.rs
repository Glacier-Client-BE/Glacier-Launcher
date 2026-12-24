//! Checks every file of an installed version against the published hashes and
//! downloads again only what is damaged.
//!
//! Unlike an install, nothing is taken on trust: not that a file exists, and
//! not the index of files that were fine once. Worlds, mods, packs and
//! settings are never looked at.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde_json::Value;

use crate::error::{JavaError, Result};
use crate::install_service::{
    collect_libraries, ensure_file, extract_native_jar, for_each_bounded, maven_libraries,
    ASSETS_BASE_URL,
};
use crate::reuse::{self, Expected, FileIndex};
use crate::util::safe_join;

/// Parallel downloads, and threads that hash.
const DOWNLOADS: usize = 8;
const HASHERS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Fine,
    Damaged,
    /// Couldn't be compared with anything, usually because of no connection.
    NotChecked,
}

#[derive(Debug, Clone, Serialize)]
pub struct Part {
    /// `game`, `libraries`, `assets` or `loader`.
    pub id: &'static str,
    pub label: String,
    pub detail: String,
    pub state: State,
    pub damaged: usize,
}

#[derive(Debug, Clone, PartialEq)]
struct Job {
    part: &'static str,
    url: String,
    dest: PathBuf,
    /// Relative path and SHA-1; the hash is empty when it wasn't published.
    expected: Expected,
    size: u64,
}

/// The result of [`check`], and what [`repair`] works from.
#[derive(Debug, Clone, Default)]
pub struct Check {
    pub parts: Vec<Part>,
    /// Bytes a repair downloads, as far as known.
    pub download_bytes: u64,
    /// Files only the loader's installer can make again (Forge, NeoForge).
    pub reinstall_loader: bool,
    jobs: Vec<Job>,
    natives: Vec<PathBuf>,
    natives_dir: Option<PathBuf>,
}

impl Check {
    pub fn damaged(&self) -> usize {
        self.parts.iter().map(|p| p.damaged).sum()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Finding {
    Fine,
    Missing,
    Wrong,
    Unknown,
}

fn look(job: &Job) -> Finding {
    if !job.dest.is_file() {
        return Finding::Missing;
    }
    if job.expected.sha1.is_empty() {
        return Finding::Unknown;
    }
    match reuse::sha1_file(&job.dest) {
        Some(sha1) if sha1.eq_ignore_ascii_case(&job.expected.sha1) => Finding::Fine,
        Some(_) => Finding::Wrong,
        None => Finding::Unknown,
    }
}

/// Hashes `jobs` on a few threads. Blocking.
fn look_at_all(jobs: &[Job], progress: &(dyn Fn(usize) + Sync)) -> Vec<Finding> {
    let next = AtomicUsize::new(0);
    let found = Mutex::new(vec![Finding::Unknown; jobs.len()]);
    std::thread::scope(|scope| {
        for _ in 0..HASHERS {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(job) = jobs.get(i) else { break };
                let finding = look(job);
                if let Ok(mut found) = found.lock() {
                    found[i] = finding;
                }
                progress(i + 1);
            });
        }
    });
    found.into_inner().unwrap_or_default()
}

fn size_of(v: &Value) -> u64 {
    v.get("size").and_then(Value::as_u64).unwrap_or(0)
}

/// Sizes by destination, for what the download will cost.
fn library_sizes(root: &Value) -> HashMap<String, u64> {
    let mut out = HashMap::new();
    let libs = root.get("libraries").and_then(Value::as_array);
    for dl in libs
        .into_iter()
        .flatten()
        .filter_map(|l| l.get("downloads"))
    {
        let classified = dl
            .get("classifiers")
            .and_then(Value::as_object)
            .into_iter()
            .flat_map(|m| m.values());
        for file in dl.get("artifact").into_iter().chain(classified) {
            if let Some(path) = file.get("path").and_then(Value::as_str) {
                out.insert(format!("libraries/{path}"), size_of(file));
            }
        }
    }
    out
}

/// The objects of an asset index.
fn asset_jobs(index: &Value, mc_dir: &Path) -> Vec<Job> {
    let objects = mc_dir.join("assets").join("objects");
    let mut seen = HashSet::new();
    index
        .get("objects")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|m| m.values())
        .filter_map(|o| {
            let hash = o.get("hash")?.as_str()?;
            let ok = hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit());
            // Several names can share one object.
            (ok && seen.insert(hash.to_string())).then(|| {
                let sub = &hash[..2];
                Job {
                    part: "assets",
                    url: format!("{ASSETS_BASE_URL}/{sub}/{hash}"),
                    dest: objects.join(sub).join(hash),
                    expected: Expected::new(format!("assets/objects/{sub}/{hash}"), hash),
                    size: size_of(o),
                }
            })
        })
        .collect()
}

fn asset_index_job(root: &Value, mc_dir: &Path) -> Option<Job> {
    let idx = root.get("assetIndex")?;
    let id = idx.get("id")?.as_str()?;
    let name = format!("{id}.json");
    Some(Job {
        part: "assets",
        url: idx.get("url")?.as_str()?.to_string(),
        dest: safe_join(&mc_dir.join("assets").join("indexes"), &name)?,
        expected: Expected::new(
            format!("assets/indexes/{name}"),
            idx.get("sha1").and_then(Value::as_str).unwrap_or_default(),
        ),
        size: size_of(idx),
    })
}

fn words(missing: usize, wrong: usize) -> String {
    let count = |n: usize, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    };
    [
        count(missing, "is missing", "are missing"),
        count(wrong, "is damaged", "are damaged"),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ")
}

/// Checks the installed version `id` and everything it inherits from.
/// `progress` gets `(files done, files in total)`.
pub async fn check(
    client: &reqwest::Client,
    mc_dir: &Path,
    id: &str,
    progress: impl Fn(usize, usize) + Send + Sync + 'static,
) -> Result<Check> {
    let mut jobs: Vec<Job> = Vec::new();
    let mut natives = Vec::new();
    let mut chain: Vec<(String, Value)> = Vec::new();
    let mut cur = Some(id.to_string());
    while let Some(version) = cur.take().filter(|_| chain.len() < 16) {
        let path = mc_dir
            .join("versions")
            .join(&version)
            .join(format!("{version}.json"));
        let root: Value = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .ok_or_else(|| JavaError::VersionNotInstalled(version.clone()))?;
        cur = root
            .get("inheritsFrom")
            .and_then(Value::as_str)
            .filter(|p| !p.is_empty())
            .map(str::to_string);
        chain.push((version, root));
    }
    let vanilla = chain.last().map(|(v, _)| v.clone()).unwrap_or_default();

    for (version, root) in &chain {
        let part = if *version == vanilla {
            "libraries"
        } else {
            "loader"
        };
        let sizes = library_sizes(root);
        let (libs, jars) = collect_libraries(root, mc_dir);
        for lib in libs {
            let rel = lib
                .dest
                .strip_prefix(mc_dir)
                .unwrap_or(&lib.dest)
                .to_string_lossy()
                .replace('\\', "/");
            let expected = lib
                .expected
                .unwrap_or_else(|| Expected::new(rel.clone(), ""));
            jobs.push(Job {
                part,
                url: lib.url,
                dest: lib.dest,
                size: sizes.get(&rel).copied().unwrap_or(0),
                expected,
            });
        }
        natives.extend(jars);
        for (url, dest, rel, sha1) in maven_libraries(root, mc_dir) {
            jobs.push(Job {
                part: "loader",
                url,
                dest,
                expected: Expected::new(rel, sha1.unwrap_or_default()),
                size: 0,
            });
        }
        if let Some(jar) = root.pointer("/downloads/client") {
            if *version == vanilla {
                jobs.push(Job {
                    part: "game",
                    url: jar
                        .get("url")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    dest: mc_dir
                        .join("versions")
                        .join(version)
                        .join(format!("{version}.jar")),
                    expected: Expected::new(
                        format!("versions/{version}/{version}.jar"),
                        jar.get("sha1").and_then(Value::as_str).unwrap_or_default(),
                    ),
                    size: size_of(jar),
                });
            }
        }
    }

    // The index first: it says which sounds and textures there should be.
    let index_job = chain
        .last()
        .and_then(|(_, root)| asset_index_job(root, mc_dir));
    let mut index_is_bad = false;
    if let Some(job) = index_job {
        let index = std::fs::read(&job.dest)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        match index {
            Some(index) => jobs.extend(asset_jobs(&index, mc_dir)),
            None => index_is_bad = true,
        }
        jobs.push(job);
    }

    // The same library can be named by the loader and the game.
    let mut seen = HashSet::new();
    jobs.retain(|j| seen.insert(j.dest.clone()));

    // Maven repositories publish a file's hash beside it.
    let client = client.clone();
    let unhashed: Vec<(usize, String)> = jobs
        .iter()
        .enumerate()
        .filter(|(_, j)| j.expected.sha1.is_empty() && !j.url.is_empty())
        .map(|(i, j)| (i, format!("{}.sha1", j.url)))
        .collect();
    let hashes = Arc::new(Mutex::new(Vec::new()));
    let _ = for_each_bounded(
        unhashed,
        DOWNLOADS,
        |(i, url)| {
            let (client, hashes) = (client.clone(), Arc::clone(&hashes));
            async move {
                if let Ok(text) = crate::download::get_string(&client, &url).await {
                    let sha1 = text.split_whitespace().next().unwrap_or_default();
                    if sha1.len() == 40 {
                        if let Ok(mut all) = hashes.lock() {
                            all.push((i, sha1.to_string()));
                        }
                    }
                }
                Ok(())
            }
        },
        |_| {},
    )
    .await;
    if let Ok(all) = hashes.lock() {
        for (i, sha1) in all.iter() {
            jobs[*i].expected.sha1 = sha1.clone();
        }
    }

    let total = jobs.len();
    let (jobs, findings) = tokio::task::spawn_blocking(move || {
        let findings = look_at_all(&jobs, &|done| progress(done, total));
        (jobs, findings)
    })
    .await
    .map_err(|e| JavaError::Other(format!("the check stopped: {e}")))?;

    // Files the profile needs but nobody offers for download: made by the
    // Forge or NeoForge installer.
    let known: HashSet<&PathBuf> = jobs.iter().map(|j| &j.dest).collect();
    let made_by_installer = crate::launcher::read_version_profile(id, mc_dir)
        .map(|p| {
            p.libraries
                .iter()
                .filter(|l| !known.contains(&l.path))
                .filter(|l| !is_readable_jar(&l.path))
                .count()
        })
        .unwrap_or(0);

    let mut out = Check {
        reinstall_loader: made_by_installer > 0 && chain.len() > 1,
        natives,
        natives_dir: Some(mc_dir.join("versions").join(&vanilla).join("natives")),
        ..Default::default()
    };
    let labels = [
        ("game", "Game".to_string(), format!("Minecraft {vanilla}")),
        ("libraries", "Libraries".into(), "All files match".into()),
        (
            "assets",
            "Sounds and textures".into(),
            "All files match".into(),
        ),
        ("loader", "Mod loader".into(), id.to_string()),
    ];
    for (part, label, fine) in labels {
        let of = |f: Finding| {
            jobs.iter()
                .zip(&findings)
                .filter(|(j, found)| j.part == part && **found == f)
                .count()
        };
        let (mut missing, wrong, unknown) = (
            of(Finding::Missing),
            of(Finding::Wrong),
            of(Finding::Unknown),
        );
        if part == "loader" {
            if chain.len() < 2 {
                continue;
            }
            missing += made_by_installer;
        }
        let damaged = missing + wrong;
        out.parts.push(Part {
            id: part,
            label,
            detail: if part == "assets" && index_is_bad {
                "The list of files is missing, so more may be".into()
            } else if damaged > 0 {
                words(missing, wrong)
            } else if unknown > 0 {
                "No connection to compare with the official files".into()
            } else {
                fine
            },
            state: if damaged > 0 {
                State::Damaged
            } else if unknown > 0 {
                State::NotChecked
            } else {
                State::Fine
            },
            damaged,
        });
    }
    out.jobs = jobs
        .into_iter()
        .zip(findings)
        .filter(|(_, f)| matches!(f, Finding::Missing | Finding::Wrong))
        .map(|(j, _)| j)
        .collect();
    out.download_bytes = out.jobs.iter().map(|j| j.size).sum();
    Ok(out)
}

fn is_readable_jar(path: &Path) -> bool {
    std::fs::File::open(path).is_ok_and(|f| zip::ZipArchive::new(f).is_ok())
}

/// Downloads what [`check`] found damaged. The game must not run.
pub async fn repair(
    client: &reqwest::Client,
    mc_dir: &Path,
    check: &Check,
    mut progress: impl FnMut(usize, usize),
) -> Result<()> {
    let roots = Arc::new(reuse::discover_roots(mc_dir));
    let index_path = mc_dir.join(reuse::INDEX_FILE_NAME);
    let index = Arc::new(Mutex::new(FileIndex::load(&index_path)));

    let mut jobs = check.jobs.clone();
    // A missing index hides which objects are missing, so get it first.
    if let Some(at) = jobs
        .iter()
        .position(|j| j.expected.rel.starts_with("assets/indexes/"))
    {
        let job = jobs.remove(at);
        fetch(client, &roots, &index, &job).await?;
        let list: Value = serde_json::from_slice(
            &std::fs::read(&job.dest).map_err(crate::error::io_err(&job.dest))?,
        )?;
        let mut known: HashSet<PathBuf> = jobs.iter().map(|j| j.dest.clone()).collect();
        for j in asset_jobs(&list, mc_dir) {
            if !j.dest.is_file() && known.insert(j.dest.clone()) {
                jobs.push(j);
            }
        }
    }

    let total = jobs.len();
    progress(0, total);
    let result = for_each_bounded(
        jobs,
        DOWNLOADS,
        |job| {
            let (client, roots, index) = (client.clone(), Arc::clone(&roots), Arc::clone(&index));
            async move { fetch(&client, &roots, &index, &job).await }
        },
        |done| progress(done, total),
    )
    .await;
    if let Ok(guard) = index.lock() {
        let _ = guard.save(&index_path);
    }
    result?;

    // Unpacked again as a whole: a damaged one can have the right size.
    if let Some(dir) = check
        .natives_dir
        .clone()
        .filter(|_| !check.natives.is_empty())
    {
        let jars = check.natives.clone();
        tokio::task::spawn_blocking(move || -> Result<()> {
            std::fs::create_dir_all(&dir).map_err(crate::error::io_err(&dir))?;
            jars.iter()
                .filter(|j| j.is_file())
                .try_for_each(|j| extract_native_jar(j, &dir, true))
        })
        .await
        .map_err(|e| JavaError::Other(format!("unpacking stopped: {e}")))??;
    }
    Ok(())
}

async fn fetch(
    client: &reqwest::Client,
    roots: &Arc<Vec<PathBuf>>,
    index: &Arc<Mutex<FileIndex>>,
    job: &Job,
) -> Result<()> {
    // Out of the way first: the index may still call this file good.
    if job.dest.is_file() {
        std::fs::remove_file(&job.dest).map_err(crate::error::io_err(&job.dest))?;
    }
    let expected = (!job.expected.sha1.is_empty()).then(|| job.expected.clone());
    ensure_file(
        client.clone(),
        Arc::clone(roots),
        Arc::clone(index),
        job.url.clone(),
        job.dest.clone(),
        expected,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";

    /// A version whose every file holds "abc".
    fn install(mc: &Path) {
        let write = |rel: &str, bytes: &[u8]| {
            let path = mc.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        };
        let version = serde_json::json!({
            "mainClass": "x", "assets": "1",
            "downloads": { "client": { "url": "http://127.0.0.1:9/c.jar", "sha1": ABC, "size": 3 } },
            "assetIndex": { "id": "1", "url": "http://127.0.0.1:9/1.json", "sha1": "", "size": 5 },
            "libraries": [{ "downloads": { "artifact": {
                "path": "a/a.jar", "url": "http://127.0.0.1:9/a.jar", "sha1": ABC, "size": 3 } } }]
        });
        write("versions/1.0/1.0.json", version.to_string().as_bytes());
        write("versions/1.0/1.0.jar", b"abc");
        write("libraries/a/a.jar", b"abc");
        let index = serde_json::json!({ "objects": {
            "x": { "hash": ABC, "size": 3 }, "y": { "hash": ABC, "size": 3 } } });
        write("assets/indexes/1.json", index.to_string().as_bytes());
        write(&format!("assets/objects/a9/{ABC}"), b"abc");
    }

    async fn run(mc: &Path) -> Check {
        check(&crate::util::http_client(), mc, "1.0", |_, _| {})
            .await
            .unwrap()
    }

    fn state(c: &Check, id: &str) -> (State, usize) {
        let p = c.parts.iter().find(|p| p.id == id).unwrap();
        (p.state, p.damaged)
    }

    #[tokio::test]
    async fn finds_a_changed_file_even_when_the_index_calls_it_good() {
        let tmp = tempfile::tempdir().unwrap();
        let mc = tmp.path();
        install(mc);
        let c = run(mc).await;
        assert_eq!(state(&c, "game"), (State::Fine, 0));
        assert_eq!(state(&c, "libraries"), (State::Fine, 0));
        // The index's own hash wasn't published, so it can't be called fine.
        assert_eq!(state(&c, "assets"), (State::NotChecked, 0));
        assert_eq!(c.damaged(), 0);

        // Same size, other content, and recorded as good.
        let lib = mc.join("libraries/a/a.jar");
        std::fs::write(&lib, b"abd").unwrap();
        let mut index = FileIndex::default();
        index.record("libraries/a/a.jar", ABC, &lib);
        index.save(&mc.join(reuse::INDEX_FILE_NAME)).unwrap();
        std::fs::remove_file(mc.join(format!("assets/objects/a9/{ABC}"))).unwrap();

        let c = run(mc).await;
        assert_eq!(state(&c, "libraries"), (State::Damaged, 1));
        // Two names, one object.
        assert_eq!(state(&c, "assets"), (State::Damaged, 1));
        assert_eq!(c.download_bytes, 6);
        assert!(!c.reinstall_loader);
    }

    #[tokio::test]
    async fn a_file_only_the_installer_can_make_asks_for_a_reinstall() {
        let tmp = tempfile::tempdir().unwrap();
        let mc = tmp.path();
        install(mc);
        let dir = mc.join("versions/1.0-forge-1");
        std::fs::create_dir_all(&dir).unwrap();
        let forge = serde_json::json!({ "inheritsFrom": "1.0", "libraries": [
            { "downloads": { "artifact": { "path": "f/client.jar", "url": "", "sha1": ABC } } }]});
        std::fs::write(dir.join("1.0-forge-1.json"), forge.to_string()).unwrap();
        let c = check(&crate::util::http_client(), mc, "1.0-forge-1", |_, _| {})
            .await
            .unwrap();
        assert!(c.reinstall_loader);
        assert_eq!(state(&c, "loader"), (State::Damaged, 1));
        assert!(c.jobs.is_empty());
    }

    /// Damages a real library in a temp folder and gets it back.
    /// `cargo test -p gl-java -- --ignored real_repair`
    #[tokio::test]
    #[ignore = "needs the internet"]
    async fn real_repair_brings_a_library_back() {
        let tmp = tempfile::tempdir().unwrap();
        let mc = tmp.path();
        install(mc);
        let url = "https://libraries.minecraft.net/com/mojang/logging/1.1.1/logging-1.1.1.jar";
        let client = crate::util::http_client();
        let sha1 = crate::download::get_string(&client, &format!("{url}.sha1"))
            .await
            .unwrap();
        let version = serde_json::json!({ "mainClass": "x", "libraries": [{ "downloads": {
            "artifact": { "path": "a/a.jar", "url": url, "sha1": sha1.trim(), "size": 1 } } }]});
        std::fs::write(mc.join("versions/1.0/1.0.json"), version.to_string()).unwrap();
        let c = run(mc).await;
        assert_eq!(c.damaged(), 1);
        repair(&client, mc, &c, |_, _| {}).await.unwrap();
        assert_eq!(run(mc).await.damaged(), 0);
    }
}
