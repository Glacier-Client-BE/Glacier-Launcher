//! Port of `Services/JavaInstallService.cs`: downloads a Java Edition
//! version's client jar, libraries, and assets.
//!
//! Library and asset downloads run with bounded concurrency (matching the C#
//! `Parallel.ForEachAsync(..., 6)` intent, with a higher cap for the many small
//! asset objects). There's still no sha1 verification against existing files;
//! replace with `gl_download` (checksum-verified) once available.

use crate::download;
use crate::error::{io_err, JavaError, Result};
use crate::models::JavaVersion;
use crate::reuse::{self, Expected, FileIndex};
use crate::util::safe_join;
use futures_util::StreamExt;
use serde_json::Value;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub(crate) const ASSETS_BASE_URL: &str = "https://resources.download.minecraft.net";
/// Max in-flight HTTP downloads (and hash checks) for libraries and assets.
const DOWNLOAD_CONCURRENCY: usize = 8;

/// Runs `work` over `items` with at most `cap` futures in flight, calling
/// `progress` with the running count after each one. The first error stops
/// the run and is returned; unfinished futures are dropped.
pub(crate) async fn for_each_bounded<T, Fut, W, P>(
    items: Vec<T>,
    cap: usize,
    work: W,
    mut progress: P,
) -> Result<()>
where
    W: FnMut(T) -> Fut,
    Fut: Future<Output = Result<()>>,
    P: FnMut(usize),
{
    let mut stream =
        futures_util::stream::iter(items.into_iter().map(work)).buffer_unordered(cap.max(1));
    let mut done = 0usize;
    while let Some(res) = stream.next().await {
        res?;
        done += 1;
        progress(done);
    }
    Ok(())
}

/// Makes sure `dest` holds the file `expected` describes, using the cheapest
/// source that works: an existing file verified through the index (or hashed
/// once), a verified copy from another launcher, or a download. A download
/// that is pinned by a SHA-1 is hashed afterwards, and a mismatch is an error.
pub(crate) async fn ensure_file(
    client: reqwest::Client,
    roots: Arc<Vec<PathBuf>>,
    index: Arc<Mutex<FileIndex>>,
    url: String,
    dest: PathBuf,
    expected: Option<Expected>,
) -> Result<()> {
    match &expected {
        Some(exp) => {
            let (idx, e, d) = (Arc::clone(&index), exp.clone(), dest.clone());
            if tokio::task::spawn_blocking(move || reuse::check_existing(&idx, &e, &d))
                .await
                .unwrap_or(false)
            {
                return Ok(());
            }
        }
        None => {
            if dest.is_file() {
                return Ok(());
            }
        }
    }

    if try_reuse(&roots, expected.as_ref(), &dest).await {
        if let Some(exp) = &expected {
            let (idx, e, d) = (Arc::clone(&index), exp.clone(), dest.clone());
            let _ = tokio::task::spawn_blocking(move || reuse::record_verified(&idx, &e, &d)).await;
        }
        return Ok(());
    }

    // TODO: replace with gl_download once available
    download::download_to_file(&client, &url, &dest).await?;

    if let Some(exp) = expected {
        let (idx, e, d) = (Arc::clone(&index), exp.clone(), dest.clone());
        let verified = tokio::task::spawn_blocking(move || {
            if reuse::check_existing(&idx, &e, &d) {
                true
            } else {
                let _ = std::fs::remove_file(&d);
                false
            }
        })
        .await
        .unwrap_or(false);
        if !verified {
            return Err(JavaError::Other(format!(
                "checksum mismatch for {} downloaded from {url}",
                exp.rel
            )));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct InstallProgress {
    pub stage: String,
    pub percent: f64,
    pub files_done: usize,
    pub files_total: usize,
}

pub(crate) struct DownloadJob {
    pub(crate) url: String,
    pub(crate) dest: PathBuf,
    pub(crate) expected: Option<Expected>,
}

struct AssetJob {
    url: String,
    dest: PathBuf,
    virtual_path: Option<String>,
    expected: Option<Expected>,
}

/// Places a verified copy of `expected` at `dest` from another launcher's
/// folder when one exists. `false` means the caller should download.
async fn try_reuse(roots: &Arc<Vec<PathBuf>>, expected: Option<&Expected>, dest: &Path) -> bool {
    let Some(expected) = expected.cloned() else {
        return false;
    };
    if roots.is_empty() {
        return false;
    }
    let roots = Arc::clone(roots);
    let dest = dest.to_path_buf();
    tokio::task::spawn_blocking(move || reuse::reuse_into(&roots, &expected, &dest))
        .await
        .unwrap_or(false)
}

pub struct InstallService {
    client: reqwest::Client,
}

impl Default for InstallService {
    fn default() -> Self {
        Self::new()
    }
}

impl InstallService {
    pub fn new() -> Self {
        Self {
            client: crate::util::http_client(),
        }
    }

    /// Install `version` into `mc_dir` (client jar, libraries, natives,
    /// asset index + objects). Mirrors `InstallAsync`.
    pub async fn install(
        &self,
        version: &JavaVersion,
        mc_dir: &Path,
        mut report: impl FnMut(&InstallProgress),
    ) -> Result<()> {
        if version.url.is_empty() {
            return Err(JavaError::Other(format!(
                "version {} is missing a manifest URL — refresh the Java versions list",
                version.id
            )));
        }

        let mut progress = InstallProgress::default();
        let mut tick = |stage: &str,
                        percent: f64,
                        done: usize,
                        total: usize,
                        report: &mut dyn FnMut(&InstallProgress)| {
            progress.stage = stage.to_string();
            progress.percent = percent;
            progress.files_done = done;
            progress.files_total = total;
            report(&progress);
        };

        let version_dir = mc_dir.join("versions").join(&version.id);
        tokio::fs::create_dir_all(&version_dir)
            .await
            .map_err(io_err(&version_dir))?;

        tick("Downloading version metadata…", 1.0, 0, 0, &mut report);
        let version_json_path = version_dir.join(format!("{}.json", version.id));
        // TODO: replace with gl_download once available
        let version_json_text = download::get_string(&self.client, &version.url).await?;

        let root: Value = serde_json::from_str(&version_json_text)?;

        // Other launchers' folders are looked at once per install.
        let roots = Arc::new(reuse::discover_roots(mc_dir));
        // Verified files from earlier installs in this folder; saved at the end.
        let index_path = mc_dir.join(reuse::INDEX_FILE_NAME);
        let index = Arc::new(Mutex::new(FileIndex::load(&index_path)));

        tick("Downloading client jar…", 4.0, 0, 0, &mut report);
        if let Some(client_dl) = root.get("downloads").and_then(|d| d.get("client")) {
            if let Some(url) = client_dl.get("url").and_then(|v| v.as_str()) {
                let jar_path = version_dir.join(format!("{}.jar", version.id));
                let expected = client_dl
                    .get("sha1")
                    .and_then(|v| v.as_str())
                    .map(|sha1| Expected::new(format!("versions/{0}/{0}.jar", version.id), sha1));
                ensure_file(
                    self.client.clone(),
                    Arc::clone(&roots),
                    Arc::clone(&index),
                    url.to_string(),
                    jar_path,
                    expected,
                )
                .await?;
            }
        }

        tick("Downloading libraries…", 8.0, 0, 0, &mut report);
        let (lib_jobs, native_jars) = collect_libraries(&root, mc_dir);
        let lib_total = lib_jobs.len();
        // Owned (url, dest, expected) tuples: a closure over `&Job` trips a
        // higher-ranked lifetime error once this future is awaited inside a
        // Tauri command.
        let pairs: Vec<(String, PathBuf, Option<Expected>)> = lib_jobs
            .iter()
            .map(|j| (j.url.clone(), j.dest.clone(), j.expected.clone()))
            .collect();
        for_each_bounded(
            pairs,
            DOWNLOAD_CONCURRENCY,
            |(url, dest, expected)| {
                ensure_file(
                    self.client.clone(),
                    Arc::clone(&roots),
                    Arc::clone(&index),
                    url,
                    dest,
                    expected,
                )
            },
            |lib_done| {
                tick(
                    &format!("Libraries ({lib_done}/{lib_total})"),
                    8.0 + lib_done as f64 * 22.0 / lib_total.max(1) as f64,
                    lib_done,
                    lib_total,
                    &mut report,
                );
            },
        )
        .await?;

        tick("Extracting natives…", 32.0, 0, 0, &mut report);
        let natives_dir = version_dir.join("natives");
        tokio::fs::create_dir_all(&natives_dir)
            .await
            .map_err(io_err(&natives_dir))?;
        // Zip extraction is blocking CPU/IO; keep it off the async runtime.
        let extract_dir = natives_dir.clone();
        tokio::task::spawn_blocking(move || -> Result<()> {
            for nj in &native_jars {
                if !nj.is_file() {
                    continue;
                }
                extract_native_jar(nj, &extract_dir, false)?;
            }
            Ok(())
        })
        .await
        .map_err(|e| JavaError::Other(format!("native extraction task failed: {e}")))??;

        tick("Downloading asset index…", 34.0, 0, 0, &mut report);
        let (asset_jobs, is_legacy, is_virtual, asset_index_name) =
            self.resolve_assets(&root, mc_dir).await?;
        let asset_total = asset_jobs.len();
        tick("Downloading assets…", 36.0, 0, asset_total, &mut report);
        // Owned (url, dest) pairs: a closure over `&Job` trips a higher-ranked
        // lifetime error once this future is awaited inside a Tauri command.
        let pairs: Vec<(String, PathBuf, Option<Expected>)> = asset_jobs
            .iter()
            .map(|j| (j.url.clone(), j.dest.clone(), j.expected.clone()))
            .collect();
        for_each_bounded(
            pairs,
            DOWNLOAD_CONCURRENCY,
            |(url, dest, expected)| {
                ensure_file(
                    self.client.clone(),
                    Arc::clone(&roots),
                    Arc::clone(&index),
                    url,
                    dest,
                    expected,
                )
            },
            |asset_done| {
                tick(
                    &format!("Assets ({asset_done}/{asset_total})"),
                    36.0 + asset_done as f64 * 60.0 / asset_total.max(1) as f64,
                    asset_done,
                    asset_total,
                    &mut report,
                );
            },
        )
        .await?;

        // Best effort: a failed save only means the next install hashes again.
        if let Ok(guard) = index.lock() {
            let _ = guard.save(&index_path);
        }

        if is_legacy || is_virtual {
            tick("Linking legacy/virtual assets…", 96.0, 0, 0, &mut report);
            let virt_root = if is_legacy {
                mc_dir.join("assets").join("virtual").join("legacy")
            } else {
                mc_dir
                    .join("assets")
                    .join("virtual")
                    .join(&asset_index_name)
            };
            tokio::fs::create_dir_all(&virt_root)
                .await
                .map_err(io_err(&virt_root))?;
            for job in &asset_jobs {
                let Some(vpath) = &job.virtual_path else {
                    continue;
                };
                // Object names come from the asset index JSON; never let one
                // write outside the virtual asset root.
                let Some(dest) = safe_join(&virt_root, vpath) else {
                    continue;
                };
                if let Some(parent) = dest.parent() {
                    let _ = tokio::fs::create_dir_all(parent).await;
                }
                if !dest.exists() {
                    let part = part_path(&dest);
                    if tokio::fs::copy(&job.dest, &part).await.is_ok() {
                        let _ = tokio::fs::rename(&part, &dest).await;
                    }
                }
            }
        }

        // Written last: its presence is what marks the version as installed,
        // so an interrupted install never looks finished.
        crate::util::write_atomic(&version_json_path, &version_json_text)?;

        tick("Done", 100.0, 0, 0, &mut report);
        Ok(())
    }

    /// Downloads the missing libraries that `id` or a version it inherits
    /// from names a source for. This is how mod loader libraries (Fabric and
    /// Quilt profiles only list Maven coordinates) reach the disk.
    pub async fn repair_libraries(&self, id: &str, mc_dir: &Path) -> Result<()> {
        let mut jobs: Vec<(String, PathBuf, String, Option<String>)> = Vec::new();
        let mut cur = Some(id.to_string());
        for _ in 0..16 {
            let Some(version) = cur.take() else { break };
            let path = mc_dir
                .join("versions")
                .join(&version)
                .join(format!("{version}.json"));
            // A missing parent is the vanilla install's job.
            let Ok(text) = std::fs::read_to_string(&path) else {
                break;
            };
            let root: Value = serde_json::from_str(&text)?;
            for job in collect_libraries(&root, mc_dir).0 {
                if let Some(expected) = job.expected {
                    jobs.push((job.url, job.dest, expected.rel, Some(expected.sha1)));
                }
            }
            jobs.extend(maven_libraries(&root, mc_dir));
            cur = root
                .get("inheritsFrom")
                .and_then(Value::as_str)
                .filter(|parent| !parent.is_empty())
                .map(str::to_string);
        }
        jobs.retain(|(_, dest, _, _)| !dest.is_file());

        let roots = Arc::new(reuse::discover_roots(mc_dir));
        let index = Arc::new(Mutex::new(FileIndex::load(
            &mc_dir.join(reuse::INDEX_FILE_NAME),
        )));
        for_each_bounded(
            jobs,
            DOWNLOAD_CONCURRENCY,
            |(url, dest, rel, sha1)| {
                let (client, roots, index) =
                    (self.client.clone(), Arc::clone(&roots), Arc::clone(&index));
                async move {
                    // Maven repositories publish each file's SHA-1 beside it.
                    let sha1 = match sha1 {
                        Some(sha1) => sha1,
                        None => download::get_string(&client, &format!("{url}.sha1"))
                            .await?
                            .split_whitespace()
                            .next()
                            .unwrap_or_default()
                            .to_string(),
                    };
                    let expected = Some(Expected::new(rel, sha1));
                    ensure_file(client, roots, index, url, dest, expected).await
                }
            },
            |_| {},
        )
        .await
    }

    async fn resolve_assets(
        &self,
        version_root: &Value,
        mc_dir: &Path,
    ) -> Result<(Vec<AssetJob>, bool, bool, String)> {
        let Some(idx) = version_root.get("assetIndex") else {
            return Ok((Vec::new(), false, false, "legacy".to_string()));
        };
        let url = idx
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let index_id = idx
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("legacy")
            .to_string();
        let index_path = safe_join(
            &mc_dir.join("assets").join("indexes"),
            &format!("{index_id}.json"),
        )
        .ok_or_else(|| {
            JavaError::Other(format!(
                "asset index id {index_id:?} is not a safe file name"
            ))
        })?;

        // TODO: replace with gl_download once available
        download::download_to_file(&self.client, &url, &index_path).await?;

        let index_text = tokio::fs::read_to_string(&index_path)
            .await
            .map_err(io_err(&index_path))?;
        let index_root: Value = serde_json::from_str(&index_text)?;

        let is_legacy = index_root
            .get("map_to_resources")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let is_virtual = index_root
            .get("virtual")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let mut jobs = Vec::new();
        if let Some(objects) = index_root.get("objects").and_then(|v| v.as_object()) {
            let objects_dir = mc_dir.join("assets").join("objects");
            for (name, obj) in objects {
                let Some(hash) = obj.get("hash").and_then(|v| v.as_str()) else {
                    continue;
                };
                if hash.len() < 2 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                    continue;
                }
                let sub = &hash[..2];
                let dest = objects_dir.join(sub).join(hash);
                let url = format!("{ASSETS_BASE_URL}/{sub}/{hash}");
                let virtual_path = if is_legacy || is_virtual {
                    Some(name.clone())
                } else {
                    None
                };
                // Asset objects are named by their SHA-1.
                let expected = Some(Expected::new(format!("assets/objects/{sub}/{hash}"), hash));
                jobs.push(AssetJob {
                    url,
                    dest,
                    virtual_path,
                    expected,
                });
            }
        }

        Ok((jobs, is_legacy, is_virtual, index_id))
    }
}

pub(crate) fn collect_libraries(root: &Value, mc_dir: &Path) -> (Vec<DownloadJob>, Vec<PathBuf>) {
    let mut jobs = Vec::new();
    let mut natives = Vec::new();

    let Some(libs) = root.get("libraries").and_then(|v| v.as_array()) else {
        return (jobs, natives);
    };

    for lib in libs {
        if !rules_allow(lib) {
            continue;
        }
        let Some(dl) = lib.get("downloads") else {
            continue;
        };

        if let Some(art) = dl.get("artifact") {
            if let (Some(url), Some(path)) = (
                art.get("url").and_then(|v| v.as_str()),
                art.get("path").and_then(|v| v.as_str()),
            ) {
                if !url.is_empty() {
                    // `path` comes from the version JSON: refuse anything that
                    // would land outside `libraries/`.
                    let Some(dest) = safe_join(&mc_dir.join("libraries"), path) else {
                        continue;
                    };
                    let expected = art
                        .get("sha1")
                        .and_then(|v| v.as_str())
                        .map(|sha1| Expected::new(format!("libraries/{path}"), sha1));
                    jobs.push(DownloadJob {
                        url: url.to_string(),
                        dest,
                        expected,
                    });
                }
            }
        }

        if let (Some(classifiers), Some(key)) = (
            dl.get("classifiers").filter(|c| c.is_object()),
            lib.get("natives")
                .and_then(|n| n.get("windows"))
                .and_then(|v| v.as_str()),
        ) {
            let key = key.replace("${arch}", "64");
            if let Some(native) = classifiers.get(&key) {
                if let (Some(url), Some(path)) = (
                    native.get("url").and_then(|v| v.as_str()),
                    native.get("path").and_then(|v| v.as_str()),
                ) {
                    if !url.is_empty() {
                        let Some(dest) = safe_join(&mc_dir.join("libraries"), path) else {
                            continue;
                        };
                        let expected = native
                            .get("sha1")
                            .and_then(|v| v.as_str())
                            .map(|sha1| Expected::new(format!("libraries/{path}"), sha1));
                        jobs.push(DownloadJob {
                            url: url.to_string(),
                            dest: dest.clone(),
                            expected,
                        });
                        natives.push(dest);
                    }
                }
            }
        }
    }

    (jobs, natives)
}

/// `(url, destination, path relative to the base folder, sha1 if listed)` for
/// libraries given as a Maven coordinate plus repository `url`.
pub(crate) fn maven_libraries(
    root: &Value,
    mc_dir: &Path,
) -> Vec<(String, PathBuf, String, Option<String>)> {
    let libraries_dir = mc_dir.join("libraries");
    let Some(libs) = root.get("libraries").and_then(Value::as_array) else {
        return Vec::new();
    };
    libs.iter()
        .filter(|lib| rules_allow(lib) && lib.get("downloads").is_none())
        .filter_map(|lib| {
            let name = lib.get("name")?.as_str()?;
            let base = lib.get("url")?.as_str()?.trim_end_matches('/');
            let path = crate::launcher::maven_coord_to_path(mc_dir, name)?;
            let rel = path
                .strip_prefix(&libraries_dir)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            let dest = safe_join(&libraries_dir, &rel)?;
            let sha1 = lib.get("sha1").and_then(Value::as_str).map(str::to_string);
            (!base.is_empty()).then(|| {
                (
                    format!("{base}/{rel}"),
                    dest,
                    format!("libraries/{rel}"),
                    sha1,
                )
            })
        })
        .collect()
}

fn rules_allow(el: &Value) -> bool {
    let Some(rules) = el.get("rules").and_then(|v| v.as_array()) else {
        return true;
    };
    let mut allowed = false;
    for rule in rules {
        let action = rule
            .get("action")
            .and_then(|v| v.as_str())
            .unwrap_or("allow");
        if let Some(os) = rule.get("os") {
            if let Some(name) = os.get("name").and_then(|v| v.as_str()) {
                if !name.eq_ignore_ascii_case("windows") {
                    continue;
                }
            }
        }
        allowed = action == "allow";
    }
    allowed
}

/// `<file>.part` beside `path`, for writing before the rename.
fn part_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".part");
    PathBuf::from(name)
}

/// `again` replaces files that already have the right size too.
pub(crate) fn extract_native_jar(jar_path: &Path, dest_dir: &Path, again: bool) -> Result<()> {
    let file = std::fs::File::open(jar_path).map_err(io_err(jar_path))?;
    let mut archive = zip::ZipArchive::new(file)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name().unwrap_or_default().to_string();
        if name.starts_with("META-INF/") {
            continue;
        }
        let Some(file_name) = Path::new(&name).file_name() else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        let dest = dest_dir.join(file_name);
        // Leave a complete file alone: a running game keeps its DLLs locked.
        if !again && std::fs::metadata(&dest).is_ok_and(|m| m.len() == entry.size()) {
            continue;
        }
        let part = part_path(&dest);
        let mut out = std::fs::File::create(&part).map_err(io_err(&part))?;
        std::io::copy(&mut entry, &mut out).map_err(io_err(&part))?;
        drop(out);
        std::fs::rename(&part, &dest).map_err(io_err(&dest))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_paths_escaping_libraries_dir_are_skipped() {
        let root = serde_json::json!({
            "libraries": [
                {
                    "downloads": { "artifact": {
                        "path": "../../../evil.jar",
                        "url": "https://libraries.minecraft.net/evil.jar",
                        "sha1": "a9993e364706816aba3e25717850c26c9cd0d89d"
                    }}
                },
                {
                    "downloads": { "artifact": {
                        "path": "com/ok/ok-1.0.jar",
                        "url": "https://libraries.minecraft.net/ok.jar"
                    }}
                }
            ]
        });
        let mc = Path::new("mc");
        let (jobs, _) = collect_libraries(&root, mc);
        assert_eq!(jobs.len(), 1);
        assert_eq!(
            jobs[0].dest,
            mc.join("libraries")
                .join("com")
                .join("ok")
                .join("ok-1.0.jar")
        );
    }

    #[test]
    fn mod_loader_maven_libraries_have_a_download_source() {
        let root = serde_json::json!({ "libraries": [
            { "name": "net.fabricmc:fabric-loader:0.15.0", "url": "https://maven.fabricmc.net/" },
            { "name": "a:b:1", "url": "" },
            { "name": "..:..:..", "url": "https://maven.fabricmc.net/" }
        ]});
        let jobs = maven_libraries(&root, Path::new("mc"));
        assert_eq!(jobs.len(), 1);
        assert_eq!(
            jobs[0].0,
            "https://maven.fabricmc.net/net/fabricmc/fabric-loader/0.15.0/fabric-loader-0.15.0.jar"
        );
    }

    #[test]
    fn bounded_runner_never_exceeds_cap_and_reports_every_item() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        const CAP: usize = 8;
        const ITEMS: usize = 60;
        let in_flight = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let ticks = Arc::new(AtomicUsize::new(0));

        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        rt.block_on(async {
            let (f, p, t) = (in_flight.clone(), peak.clone(), ticks.clone());
            for_each_bounded(
                (0..ITEMS).collect::<Vec<_>>(),
                CAP,
                move |_i: usize| {
                    let (f, p) = (f.clone(), p.clone());
                    async move {
                        let now = f.fetch_add(1, Ordering::SeqCst) + 1;
                        p.fetch_max(now, Ordering::SeqCst);
                        // Yield so the other in-flight items get polled too.
                        for _ in 0..3 {
                            tokio::task::yield_now().await;
                        }
                        f.fetch_sub(1, Ordering::SeqCst);
                        Ok(())
                    }
                },
                move |_done| {
                    t.fetch_add(1, Ordering::SeqCst);
                },
            )
            .await
            .unwrap();
        });

        assert_eq!(ticks.load(Ordering::SeqCst), ITEMS);
        let peak = peak.load(Ordering::SeqCst);
        assert!(peak <= CAP, "peak in-flight {peak} exceeded cap {CAP}");
        assert!(peak > 1, "work never ran concurrently (peak {peak})");
    }

    #[test]
    fn bounded_runner_stops_at_first_error() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let result = rt.block_on(for_each_bounded(
            (0..5usize).collect::<Vec<_>>(),
            2,
            |i: usize| async move {
                if i == 3 {
                    Err(JavaError::Other("boom".into()))
                } else {
                    Ok(())
                }
            },
            |_| {},
        ));
        assert!(result.is_err());
    }

    /// Real download of the libraries (not the assets) of a Fabric version.
    /// Run by hand: `cargo test -p gl-java -- --ignored real_fabric`
    #[tokio::test]
    #[ignore = "needs the internet"]
    async fn real_fabric_profile_gets_every_library() {
        let tmp = tempfile::tempdir().unwrap();
        let mc = tmp.path();
        let client = crate::util::http_client();
        let versions = crate::VersionService::new(mc.join("cache.json"))
            .get_versions(&mc.join("versions"), None)
            .await
            .unwrap();
        let vanilla = versions.iter().find(|v| v.id == "1.21.11").unwrap();
        let json = download::get_string(&client, &vanilla.url).await.unwrap();
        let dir = mc.join("versions").join("1.21.11");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("1.21.11.json"), json).unwrap();
        std::fs::write(dir.join("1.21.11.jar"), b"x").unwrap();
        let id = crate::mod_loader::install_fabric(&client, &mc.join("versions"), "1.21.11", None)
            .await
            .unwrap();

        assert!(!crate::launcher::is_version_installed(&id, mc));
        InstallService::new()
            .repair_libraries(&id, mc)
            .await
            .unwrap();
        let profile = crate::launcher::read_version_profile(&id, mc).unwrap();
        assert_eq!(
            crate::launcher::missing_files(&profile, mc),
            Vec::<PathBuf>::new()
        );
        assert!(profile.main_class.contains("fabric"));
        assert!(profile.supports_quick_play);
    }
}
