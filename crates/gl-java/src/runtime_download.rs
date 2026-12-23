//! Port of `Services/JavaRuntimeDownloadService.cs`: downloads Adoptium JVM
//! runtimes for a given major version.

use crate::download;
use crate::error::{io_err, JavaError, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Numbers the working folders, so two attempts never share one.
static STAGE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// One download/extract at a time, across every service instance.
static INSTALL_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Debug, Deserialize)]
struct AdoptiumBinary {
    package: AdoptiumPackage,
}

#[derive(Debug, Deserialize)]
struct AdoptiumPackage {
    link: String,
    #[serde(default)]
    name: String,
    /// SHA-256 of the archive.
    #[serde(default)]
    checksum: String,
}

#[derive(Debug, Deserialize)]
struct AdoptiumRelease {
    binary: AdoptiumBinary,
}

pub struct RuntimeDownloadService {
    client: reqwest::Client,
    runtimes_root: PathBuf,
}

impl RuntimeDownloadService {
    pub fn new(runtimes_root: PathBuf) -> Self {
        Self {
            client: crate::util::http_client(),
            runtimes_root,
        }
    }

    /// Default runtimes root: `%USERPROFILE%\Glacier Launcher\runtimes`.
    pub fn default_runtimes_root(home: &Path) -> PathBuf {
        home.join("Glacier Launcher").join("runtimes")
    }

    /// Find an already-downloaded `javaw.exe` for `major`, if any.
    pub fn get_cached_javaw(&self, major: u32) -> Option<PathBuf> {
        Self::cached_javaw_under(&self.runtimes_root, major)
    }

    pub(crate) fn cached_javaw_under(runtimes_root: &Path, major: u32) -> Option<PathBuf> {
        let dir = runtimes_root.join(format!("java-{major}"));
        // Earlier builds unpacked straight into this folder and removed the
        // archive last, so a leftover archive means it was interrupted.
        if dir.join(format!("java-{major}.zip")).exists()
            || dir.join(format!("java-{major}.zip.part")).exists()
        {
            return None;
        }
        find_first_named(&dir, "javaw.exe")
    }

    /// Folders of downloads that an earlier run left halfway. This run's own are
    /// kept: a stopped launch may still be unpacking into one.
    fn remove_leftovers(&self, major: u32) {
        let prefix = format!("java-{major}.part-");
        let own = format!("{prefix}{}-", std::process::id());
        for entry in std::fs::read_dir(&self.runtimes_root)
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(&prefix) && !name.starts_with(&own) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }

    /// Download (or reuse a cached) Adoptium Hotspot runtime for `major` on
    /// Windows x64/aarch64, returning the path to `javaw.exe`.
    pub async fn download(
        &self,
        major: u32,
        mut on_progress: impl FnMut(&str, f64),
    ) -> Result<PathBuf> {
        if let Some(cached) = self.get_cached_javaw(major) {
            return Ok(cached);
        }
        let _guard = INSTALL_LOCK.lock().await;
        // Another caller may have finished it while this one waited.
        if let Some(cached) = self.get_cached_javaw(major) {
            return Ok(cached);
        }

        let arch = if cfg!(target_arch = "aarch64") {
            "aarch64"
        } else {
            "x64"
        };

        on_progress(&format!("Querying Adoptium for Java {major}…"), 0.0);

        // The JRE is a quarter of the size and all the game needs, but some
        // versions (16) were only published as a JDK.
        let mut package = None;
        for image in ["jre", "jdk"] {
            let info_url = format!(
                "https://api.adoptium.net/v3/assets/latest/{major}/hotspot?os=windows&architecture={arch}&image_type={image}"
            );
            let resp = self.client.get(&info_url).send().await?;
            if !resp.status().is_success() {
                return Err(JavaError::AdoptiumStatus {
                    status: resp.status().as_u16(),
                    major,
                });
            }
            let releases: Vec<AdoptiumRelease> = resp.json().await?;
            package = releases
                .into_iter()
                .map(|r| r.binary.package)
                .find(|p| p.name.to_lowercase().ends_with(".zip"));
            if package.is_some() {
                break;
            }
        }
        let package = package.ok_or(JavaError::AdoptiumNoPackage(major))?;
        if package.checksum.is_empty() {
            return Err(JavaError::Other(format!(
                "Adoptium published no checksum for Java {major}, so it can't be verified"
            )));
        }

        // Everything happens in a sibling folder that only takes the real
        // name once complete.
        let stage = self.runtimes_root.join(format!(
            "java-{major}.part-{}-{}",
            std::process::id(),
            STAGE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        self.remove_leftovers(major);
        tokio::fs::create_dir_all(&stage)
            .await
            .map_err(io_err(&stage))?;

        let zip_path = stage.join("package.zip");
        on_progress(&format!("Downloading Java {major}…"), 5.0);

        // TODO: replace with gl_download once available
        let result = match download::download_to_file(&self.client, &package.link, &zip_path).await
        {
            Ok(()) => {
                on_progress(&format!("Checking and extracting Java {major}…"), 88.0);
                let (root, stage, sha256) = (
                    self.runtimes_root.clone(),
                    stage.clone(),
                    package.checksum.clone(),
                );
                // Hashing and extraction are blocking; keep them off the
                // async runtime.
                tokio::task::spawn_blocking(move || install_archive(&root, &stage, &sha256, major))
                    .await
                    .map_err(|e| JavaError::Other(format!("extract task failed: {e}")))
                    .and_then(|r| r)
            }
            Err(e) => Err(e),
        };
        if result.is_err() {
            let _ = tokio::fs::remove_dir_all(&stage).await;
        }
        let javaw = result?;

        on_progress(&format!("Java {major} ready."), 100.0);
        Ok(javaw)
    }
}

/// Verifies `stage/package.zip`, unpacks it inside `stage` and renames `stage`
/// to `java-{major}`.
fn install_archive(root: &Path, stage: &Path, sha256: &str, major: u32) -> Result<PathBuf> {
    let zip_path = stage.join("package.zip");
    let mut hasher = Sha256::new();
    let mut file = std::fs::File::open(&zip_path).map_err(io_err(&zip_path))?;
    std::io::copy(&mut file, &mut hasher).map_err(io_err(&zip_path))?;
    let actual: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if !actual.eq_ignore_ascii_case(sha256) {
        return Err(JavaError::Other(format!(
            "checksum mismatch for the Java {major} download"
        )));
    }

    drop(file);
    extract_zip(&zip_path, stage)?;
    std::fs::remove_file(&zip_path).map_err(io_err(&zip_path))?;
    if find_first_named(stage, "javaw.exe").is_none() {
        return Err(JavaError::JavawNotFoundAfterExtract {
            major,
            dir: stage.to_path_buf(),
        });
    }

    let dest = root.join(format!("java-{major}"));
    if dest.exists() {
        if RuntimeDownloadService::cached_javaw_under(root, major).is_none() {
            // A broken earlier attempt: move it out of the way first.
            let old = root.join(format!("java-{major}.old-{}", std::process::id()));
            std::fs::rename(&dest, &old).map_err(io_err(&dest))?;
            let _ = std::fs::remove_dir_all(&old);
        } else {
            let _ = std::fs::remove_dir_all(stage);
        }
    }
    if !dest.exists() {
        rename_with_retry(stage, &dest)?;
    }
    RuntimeDownloadService::cached_javaw_under(root, major)
        .ok_or(JavaError::JavawNotFoundAfterExtract { major, dir: dest })
}

/// Antivirus scanners briefly hold freshly extracted files, which makes
/// renaming their folder fail on Windows.
fn rename_with_retry(from: &Path, to: &Path) -> Result<()> {
    for _ in 0..10 {
        if std::fs::rename(from, to).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    std::fs::rename(from, to).map_err(io_err(to))
}

fn extract_zip(zip_path: &Path, dest_dir: &Path) -> Result<()> {
    let file = std::fs::File::open(zip_path).map_err(io_err(zip_path))?;
    let mut archive = zip::ZipArchive::new(file)?;
    archive.extract(dest_dir)?;
    Ok(())
}

/// Find the first file named `name` under `root`. The depth limit keeps a
/// looping link from scanning forever.
pub(crate) fn find_first_named(root: &Path, name: &str) -> Option<PathBuf> {
    let mut stack = vec![(root.to_path_buf(), 0u8)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if depth < 8 {
                    stack.push((path, depth + 1));
                }
            } else if path.file_name().and_then(|n| n.to_str()) == Some(name) {
                return Some(path);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn staged_package(root: &Path) -> (PathBuf, String) {
        let stage = root.join("java-17.part-test");
        std::fs::create_dir_all(&stage).unwrap();
        let path = stage.join("package.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.start_file(
            "jdk-17/bin/javaw.exe",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"x").unwrap();
        zip.finish().unwrap();
        let sha256 = Sha256::digest(std::fs::read(&path).unwrap())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        (stage, sha256)
    }

    #[test]
    fn an_interrupted_extraction_is_not_treated_as_installed() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("java-17");
        std::fs::create_dir_all(dir.join("jdk-17").join("bin")).unwrap();
        std::fs::write(dir.join("jdk-17").join("bin").join("javaw.exe"), b"x").unwrap();
        std::fs::write(dir.join("java-17.zip"), b"x").unwrap();
        assert_eq!(
            RuntimeDownloadService::cached_javaw_under(tmp.path(), 17),
            None
        );

        // A later complete download replaces it.
        let (stage, sha256) = staged_package(tmp.path());
        let javaw = install_archive(tmp.path(), &stage, &sha256, 17).unwrap();
        assert!(javaw.starts_with(&dir));
        assert!(!stage.exists());
        assert!(!dir.join("java-17.zip").exists());
    }

    #[test]
    fn a_download_with_the_wrong_checksum_is_not_installed() {
        let tmp = tempfile::tempdir().unwrap();
        let (stage, _) = staged_package(tmp.path());
        assert!(install_archive(tmp.path(), &stage, &"0".repeat(64), 17).is_err());
        assert!(!tmp.path().join("java-17").exists());
    }

    /// Real download of about 40 MB. Run by hand:
    /// `cargo test -p gl-java -- --ignored real_download`
    #[tokio::test]
    #[ignore = "needs the internet"]
    async fn real_download_gives_a_working_java_8() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("java-8.part-1")).unwrap();
        let service = RuntimeDownloadService::new(tmp.path().to_path_buf());
        let javaw = service.download(8, |_, _| {}).await.unwrap();
        assert_eq!(crate::launcher::detect_java_major(&javaw), 8);
        let out = std::process::Command::new(javaw.with_file_name("java.exe"))
            .arg("-version")
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&out.stderr).contains("1.8.0"));
        let names: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(names, ["java-8"]);
    }
}
