//! `release.json`, which the game writes beside its packages.

use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use crate::zipsafe::safe_part;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub date: Option<String>,
    pub notes: Vec<String>,
    pub mod_api: Option<u32>,
    pub pack_format: Option<u32>,
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

pub const PLATFORM: &str = if cfg!(target_os = "android") {
    "android-arm64"
} else if cfg!(target_os = "linux") {
    "linux-x64"
} else {
    "windows-x64"
};

pub fn parse(text: &str, game: &str) -> Result<Release, String> {
    let damaged = || "The release list is damaged.".to_string();
    let v = crate::parse_object(text).ok_or_else(damaged)?;
    let v = Value::Object(v);
    if v["schema"].as_u64().unwrap_or(1) > 1 {
        return Err("The release list needs a newer Glacier Launcher.".into());
    }
    if v["game"].as_str() != Some(game) {
        return Err("The release list is for another game.".into());
    }
    let file = &v["files"][PLATFORM];
    if file.is_null() {
        return Err("This release has no download for this computer.".into());
    }
    let text_of = |v: &Value| v.as_str().map(str::to_string);
    let mut release = Release {
        version: text_of(&v["version"]).ok_or_else(damaged)?,
        date: text_of(&v["date"]),
        notes: notes(&v["notes"]),
        mod_api: number(&v["mod_api"]),
        pack_format: number(&v["pack_format"]),
        name: text_of(&file["name"]).ok_or_else(damaged)?,
        size: file["size"].as_u64().ok_or_else(damaged)?,
        sha256: text_of(&file["sha256"]).ok_or_else(damaged)?,
    };
    // The newest build is only called "latest": its day and contents tell one
    // from the next, so an update is noticed and gets its own folder.
    if release.version == "latest" {
        let day = release.date.as_deref().unwrap_or("build");
        let build = release.sha256.get(..6).unwrap_or_default().to_lowercase();
        release.version = format!("{day}-{build}");
    }
    // All of these end up in paths or decide what is run.
    let hex = release.sha256.len() == 64 && release.sha256.bytes().all(|b| b.is_ascii_hexdigit());
    if !safe_version(&release.version) || !safe_part(&release.name) || release.size == 0 || !hex {
        return Err(damaged());
    }
    Ok(release)
}

pub(crate) fn number(v: &Value) -> Option<u32> {
    // 0 stands for a build that reads none.
    v.as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0)
}

pub(crate) fn notes(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| n.as_str().map(str::to_string))
        .collect()
}

/// Usable as a folder name.
pub fn safe_version(version: &str) -> bool {
    version.len() <= 64 && !version.starts_with('.') && safe_part(version)
}

/// Only `https`, or nothing for the built-in address.
pub fn check_source(url: &str) -> Result<String, String> {
    let url = url.trim();
    let ok = url.is_empty()
        || (url.starts_with("https://")
            && url.len() > "https://".len()
            && !url.contains(char::is_whitespace));
    ok.then(|| url.to_string())
        .ok_or_else(|| "The address has to start with https://".to_string())
}

/// The package lies beside the index.
pub fn file_url(index: &str, name: &str) -> Result<String, String> {
    let index = index.split(['?', '#']).next().unwrap_or_default();
    let (base, _) = index
        .rsplit_once('/')
        .filter(|(base, _)| base.len() >= "https://x".len())
        .ok_or("The release address has no folder.")?;
    let name = name
        .replace('%', "%25")
        .replace('#', "%23")
        .replace(' ', "%20");
    Ok(format!("{base}/{name}"))
}

pub fn verify(file: &Path, release: &Release) -> Result<(), String> {
    let (size, sha) = crate::store::hash(file).map_err(|e| crate::say("read the download", e))?;
    if size != release.size || !sha.eq_ignore_ascii_case(&release.sha256) {
        return Err("The download does not match the release. Try again later.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(extra: &str, version: &str) -> String {
        let sha = "a".repeat(64);
        format!(
            r#"{{{extra}"game":"g","version":"{version}","files":{{"{PLATFORM}":{{"name":"g.zip","size":3,"sha256":"{sha}"}}}}}}"#
        )
    }

    #[test]
    fn older_newer_damaged_and_empty_release_files() {
        let old = parse(&json("", "0.6.0"), "g").unwrap();
        assert_eq!((old.mod_api, old.notes.len()), (None, 0));
        assert!(parse(&json(r#""schema":1,"later":[1],"#, "1"), "g").is_ok());
        assert!(parse(&json(r#""schema":2,"#, "1"), "g")
            .unwrap_err()
            .contains("newer"));
        for bad in [
            json("", "../x"),
            json("", ""),
            "{".into(),
            String::new(),
            "[]".into(),
        ] {
            assert!(parse(&bad, "g").is_err(), "{bad}");
        }
        assert!(parse(&json("", "1"), "other").is_err());
    }

    #[test]
    fn each_latest_build_has_its_own_version() {
        let dated = r#""date":"2026-12-25","mod_api":0,"pack_format":1,"#;
        let first = parse(&json(dated, "latest"), "g").unwrap();
        assert_eq!(first.version, "2026-12-25-aaaaaa");
        assert_eq!((first.mod_api, first.pack_format), (None, Some(1)));
        let second = json(dated, "latest").replace(&"a".repeat(64), &"b".repeat(64));
        assert_ne!(parse(&second, "g").unwrap().version, first.version);
    }

    #[test]
    fn a_wrong_size_or_hash_is_refused() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("g.zip");
        std::fs::write(&file, "abc").unwrap();
        let mut r = parse(&json("", "1"), "g").unwrap();
        r.sha256 = crate::store::hash(&file).unwrap().1.to_uppercase();
        verify(&file, &r).unwrap();
        r.size = 4;
        assert!(verify(&file, &r).is_err());
        r.size = 3;
        r.sha256 = "0".repeat(64);
        assert!(verify(&file, &r).is_err());
    }

    #[test]
    fn only_https_sources_and_files_beside_the_index() {
        assert_eq!(check_source("  ").unwrap(), "");
        assert!(check_source("http://a/b").is_err());
        assert!(check_source("file:///x").is_err());
        assert_eq!(
            file_url("https://a.b/x/release.json?v=1", "a b.zip").unwrap(),
            "https://a.b/x/a%20b.zip"
        );
        assert!(file_url("https://a.b", "a.zip").is_err());
    }
}
