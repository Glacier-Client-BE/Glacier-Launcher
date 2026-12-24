//! Ported from `LeviLaminaService.cs`: fetches LeviLamina's latest GitHub
//! release and finds the loader DLL inside an already-extracted install.
//!
//! Actual downloading/extraction of the release archive is out of scope
//! here (see the crate-level `// TODO: wire to gl-download` notes) — this
//! module only covers the catalog/metadata side: which releases exist, which
//! asset to fetch, and whether an install should be updated.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use reqwest::Client;
use serde::Deserialize;
use serde_json::Value;

use crate::error::{ClientsError, Result};
use crate::github::{self, GitHubAsset, GitHubRelease};

pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/LiteLDev/LeviLamina/releases/latest";

const RELEASE_LIST_URL: &str =
    "https://api.github.com/repos/LiteLDev/LeviLamina/releases?per_page=100";

/// The installed release tag, inside the LeviLamina folder.
pub const VERSION_FILE: &str = ".version";
/// The tag the player picked on purpose, beside [`VERSION_FILE`].
const PIN_FILE: &str = ".pinned";

/// The resolved download target for the latest LeviLamina release.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct LeviLaminaRelease {
    pub tag: String,
    pub zip_url: String,
}

/// Fetches and parses the latest LeviLamina release from GitHub, picking
/// the Windows zip asset. Mirrors `LeviLaminaService.FetchLatestReleaseAsync`.
///
/// Responses are cached briefly by `github::get_text_cached`, replacing the
/// C# `GitHubApiCache` for this lookup.
pub async fn fetch_latest_release(http: &Client) -> Result<LeviLaminaRelease> {
    let body = github::get_text_cached(http, RELEASES_API_URL).await?;
    parse_latest_release(&body)
}

/// Parses a release JSON body into a `LeviLaminaRelease`, without a network
/// round trip. Split out from `fetch_latest_release` so the asset-picking
/// logic is unit-testable against fixture strings.
pub fn parse_latest_release(body: &str) -> Result<LeviLaminaRelease> {
    let release: GitHubRelease = github::parse_release(body)?;
    if release.tag_name.is_empty() {
        return Err(api_error(release.message.as_deref()));
    }
    let zip_url = pick_client_zip(&release)
        .map(|a| a.browser_download_url.clone())
        .unwrap_or_default();
    Ok(LeviLaminaRelease {
        tag: release.tag_name,
        zip_url,
    })
}

/// Releases ship client and server builds, each also as a debug build, and the
/// launcher needs the plain client one.
fn client_release_asset(assets: &[GitHubAsset]) -> Option<&GitHubAsset> {
    assets.iter().find(|a| {
        let name = a.name.to_ascii_lowercase();
        name.ends_with(".zip") && name.contains("client") && !name.contains("debug")
    })
}

/// Older single-zip releases fall back to the generic Windows pick, which must
/// never land on a debug or server build.
fn pick_client_zip(release: &GitHubRelease) -> Option<GitHubAsset> {
    if let Some(asset) = client_release_asset(&release.assets) {
        return Some(asset.clone());
    }
    let mut rest = release.clone();
    rest.assets.retain(|a| {
        let name = a.name.to_ascii_lowercase();
        !name.contains("debug") && !name.contains("server")
    });
    github::pick_windows_zip_asset(&rest).cloned()
}

/// GitHub answers problems with `{"message": ...}`. The raw text of a
/// rate-limit answer names the caller's address, so it is never shown.
fn api_error(message: Option<&str>) -> ClientsError {
    let limited = message.is_some_and(|m| m.to_ascii_lowercase().contains("rate limit"));
    ClientsError::InvalidInput(if limited {
        "GitHub is limiting requests from your connection. Try again in about an hour.".into()
    } else {
        "Couldn't read the LeviLamina releases from GitHub. Try again later.".into()
    })
}

/// A release that has a client build.
#[derive(Debug, Clone, PartialEq)]
pub struct ListedRelease {
    pub tag: String,
    pub published_at: String,
    pub prerelease: bool,
    pub zip_url: String,
}

#[derive(Deserialize)]
struct ListEntry {
    tag_name: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

/// The releases with a client build, newest first (GitHub's order).
pub fn parse_release_list(body: &str) -> Result<Vec<ListedRelease>> {
    let root: Value = serde_json::from_str(body)?;
    let entries = match root {
        Value::Array(entries) => entries,
        other => return Err(api_error(other.get("message").and_then(Value::as_str))),
    };
    Ok(entries
        .into_iter()
        .filter_map(|e| serde_json::from_value::<ListEntry>(e).ok())
        .filter(|e| !e.draft && is_safe_tag(&e.tag_name))
        .filter_map(|e| {
            let zip_url = client_release_asset(&e.assets)?
                .browser_download_url
                .clone();
            Some(ListedRelease {
                tag: e.tag_name,
                published_at: e.published_at.unwrap_or_default(),
                prerelease: e.prerelease,
                zip_url,
            })
        })
        .collect())
}

/// The tag is used as a file name, so only plain version characters pass.
fn is_safe_tag(tag: &str) -> bool {
    !tag.is_empty()
        && !tag.starts_with('.')
        && tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'))
}

pub async fn fetch_release_list(http: &Client) -> Result<Vec<ListedRelease>> {
    let body = github::get_text_cached(http, RELEASE_LIST_URL).await?;
    parse_release_list(&body)
}

/// Whether `tag` is the version a plain "update" would install: the newest
/// stable release in the list.
pub fn is_newest(releases: &[ListedRelease], tag: &str) -> bool {
    releases
        .iter()
        .find(|r| !r.prerelease)
        .is_some_and(|r| r.tag.eq_ignore_ascii_case(tag))
}

/// The Minecraft versions each release targets, from the levimc.org registry
/// entry for LeviLamina (`versions[].games.client`), keyed by the version
/// without its "v". Releases that don't say are left out.
pub fn parse_minecraft_targets(body: &str) -> HashMap<String, String> {
    let Ok(root) = serde_json::from_str::<Value>(body) else {
        return HashMap::new();
    };
    root.get("versions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let version = v.get("version")?.as_str()?;
            let games: Vec<&str> = v
                .get("games")?
                .get("client")?
                .as_array()?
                .iter()
                .filter_map(Value::as_str)
                .collect();
            (!games.is_empty()).then(|| (version_key(version), games.join(", ")))
        })
        .collect()
}

/// `v26.60.14` and `26.60.14` are the same release.
pub fn version_key(tag: &str) -> String {
    tag.trim_start_matches(['v', 'V']).to_ascii_lowercase()
}

/// The installed release tag, if any.
pub fn installed_version(dir: &Path) -> Option<String> {
    read_tag(&dir.join(VERSION_FILE))
}

fn read_tag(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let tag = text.trim();
    (!tag.is_empty()).then(|| tag.to_string())
}

/// Pinned only while the marker names the installed version, so a marker left
/// behind by another install expires on its own.
pub fn is_pinned(dir: &Path) -> bool {
    match (installed_version(dir), read_tag(&dir.join(PIN_FILE))) {
        (Some(installed), Some(pin)) => installed.eq_ignore_ascii_case(&pin),
        _ => false,
    }
}

/// Records what was just installed, and whether it was picked on purpose.
pub fn record_install(dir: &Path, tag: &str, pin: bool) -> Result<()> {
    let write = |name: &str| {
        gl_persistence::write_atomic(&dir.join(name), tag)
            .map_err(|e| ClientsError::Io(std::io::Error::other(e.to_string())))
    };
    if pin {
        write(PIN_FILE)?;
    } else if let Err(e) = std::fs::remove_file(dir.join(PIN_FILE)) {
        if e.kind() != std::io::ErrorKind::NotFound {
            return Err(e.into());
        }
    }
    write(VERSION_FILE)
}

/// Whether the update check leaves the installed version alone. A pinned one
/// always is; otherwise an unknown newest release (`None`) counts as outdated.
pub fn reports_up_to_date(local_tag: &str, remote_tag: Option<&str>, pinned: bool) -> bool {
    pinned || remote_tag.is_some_and(|remote| is_up_to_date(local_tag, remote))
}

/// Mirrors `LeviLaminaService.IsUpToDateAsync`'s comparison: a locally
/// stored `.version` tag against the latest release tag, case-insensitive.
pub fn is_up_to_date(local_tag: &str, remote_tag: &str) -> bool {
    local_tag.eq_ignore_ascii_case(remote_tag)
}

/// Folders inside the LeviLamina directory that hold mods, not the loader.
fn is_mod_folder(name: &str) -> bool {
    matches!(name, "plugins" | "plugins_disabled" | "old_mods") || name.starts_with("staging_")
}

/// Finds the loader DLL inside an extracted LeviLamina install directory.
/// Mirrors `LeviLaminaService.FindLoaderDll`: prefers a filename containing
/// "Lamina", then one containing "Loader", then falls back to the sole DLL
/// if there's exactly one.
pub fn find_loader_dll(levilamina_dir: &Path) -> Option<PathBuf> {
    if !levilamina_dir.is_dir() {
        return None;
    }

    let dlls: Vec<PathBuf> = collect_dlls(levilamina_dir)
        .into_iter()
        .filter(|p| {
            !p.strip_prefix(levilamina_dir)
                .ok()
                .and_then(|relative| relative.components().next())
                .and_then(|first| first.as_os_str().to_str())
                .is_some_and(is_mod_folder)
        })
        .collect();
    if dlls.is_empty() {
        return None;
    }

    dlls.iter()
        .find(|p| file_name_contains(p, "lamina"))
        .or_else(|| dlls.iter().find(|p| file_name_contains(p, "loader")))
        .cloned()
        .or_else(|| {
            if dlls.len() == 1 {
                Some(dlls[0].clone())
            } else {
                None
            }
        })
}

fn file_name_contains(path: &Path, needle: &str) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.to_ascii_lowercase().contains(needle))
        .unwrap_or(false)
}

fn collect_dlls(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(collect_dlls(&path));
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("dll"))
            .unwrap_or(false)
        {
            out.push(path);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASE_JSON: &str = r#"
    {
        "tag_name": "v1.0.5",
        "assets": [
            { "name": "LeviLamina-Windows-Release.zip", "browser_download_url": "https://example.com/win.zip" },
            { "name": "LeviLamina-Linux.tar.gz", "browser_download_url": "https://example.com/linux.tar.gz" }
        ]
    }"#;

    #[test]
    fn parses_release_and_picks_windows_zip() {
        let release = parse_latest_release(RELEASE_JSON).unwrap();
        assert_eq!(release.tag, "v1.0.5");
        assert_eq!(release.zip_url, "https://example.com/win.zip");
    }

    #[test]
    fn picks_the_client_release_build_not_debug_or_server() {
        // Asset names of the real v26.60.14 release, in GitHub's order.
        let asset = |kind: &str| {
            let name = format!("levilamina-v26.60.14-{kind}-windows-x64.zip");
            format!(r#"{{"name":"{name}","browser_download_url":"https://x/{kind}"}}"#)
        };
        let assets = [
            "client-debug",
            "client-release",
            "server-debug",
            "server-release",
        ]
        .map(asset)
        .join(",");
        let json = format!(r#"{{"tag_name":"v26.60.14","assets":[{assets}]}}"#);
        assert_eq!(
            parse_latest_release(&json).unwrap().zip_url,
            "https://x/client-release"
        );
    }

    #[test]
    fn up_to_date_is_case_insensitive() {
        assert!(is_up_to_date("v1.0.5", "V1.0.5"));
        assert!(!is_up_to_date("v1.0.4", "v1.0.5"));
        assert!(!is_up_to_date("", "v1.0.5"));
    }

    #[test]
    fn finds_loader_dll_by_name_preference() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("other.dll"), b"").unwrap();
        std::fs::write(dir.path().join("LeviLaminaLoader.dll"), b"").unwrap();

        let found = find_loader_dll(dir.path()).unwrap();
        assert_eq!(found.file_name().unwrap(), "LeviLaminaLoader.dll");
    }

    #[test]
    fn falls_back_to_sole_dll() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("mystery.dll"), b"").unwrap();

        let found = find_loader_dll(dir.path()).unwrap();
        assert_eq!(found.file_name().unwrap(), "mystery.dll");
    }

    #[test]
    fn returns_none_when_no_dlls() {
        let dir = tempfile::tempdir().unwrap();
        assert!(find_loader_dll(dir.path()).is_none());
    }

    #[test]
    fn returns_none_for_missing_directory() {
        assert!(find_loader_dll(Path::new("does/not/exist")).is_none());
    }

    #[test]
    fn asset_choice_never_picks_a_debug_or_server_build() {
        let json = r#"{"tag_name":"v2","assets":[
            {"name":"ll-client-debug-windows-x64.zip","browser_download_url":"https://x/cd"},
            {"name":"ll-server-release-windows-x64.zip","browser_download_url":"https://x/sr"}
        ]}"#;
        assert_eq!(parse_latest_release(json).unwrap().zip_url, "");
    }

    #[test]
    fn list_skips_releases_without_a_client_build() {
        let json = r#"[
          {"tag_name":"v3","published_at":"2026-01-03T00:00:00Z","prerelease":true,"assets":[
            {"name":"ll-client-release-windows-x64.zip","browser_download_url":"https://x/3"}]},
          {"tag_name":"v2","assets":[
            {"name":"ll-client-debug-windows-x64.zip","browser_download_url":"https://x/d"},
            {"name":"ll-server-release-windows-x64.zip","browser_download_url":"https://x/s"}]},
          {"tag_name":"../v1","assets":[
            {"name":"ll-client-release-windows-x64.zip","browser_download_url":"https://x/bad"}]},
          {"tag_name":"v0","draft":true,"assets":[
            {"name":"ll-client-release-windows-x64.zip","browser_download_url":"https://x/0"}]},
          {"tag_name":"v1","assets":[
            {"name":"ll-client-debug-windows-x64.zip","browser_download_url":"https://x/1d"},
            {"name":"ll-client-release-windows-x64.zip","browser_download_url":"https://x/1"}]}
        ]"#;
        let list = parse_release_list(json).unwrap();
        let tags: Vec<&str> = list.iter().map(|r| r.tag.as_str()).collect();
        assert_eq!(tags, ["v3", "v1"]);
        assert_eq!(list[1].zip_url, "https://x/1");
        assert!(
            is_newest(&list, "V1"),
            "a prerelease is not the newest stable"
        );
        assert!(!is_newest(&list, "v3"));
    }

    #[test]
    fn rate_limit_answers_give_a_clear_message() {
        let body = r#"{"message":"API rate limit exceeded for 1.2.3.4."}"#;
        for err in [
            parse_release_list(body).unwrap_err().to_string(),
            parse_latest_release(body).unwrap_err().to_string(),
        ] {
            assert!(err.contains("Try again in about an hour"), "{err}");
            assert!(!err.contains("1.2.3.4"), "{err}");
        }
    }

    #[test]
    fn minecraft_version_comes_only_from_the_registry_field() {
        let targets = parse_minecraft_targets(
            r#"{"versions":[{"version":"26.60.14","games":{"client":["1.26.60"]}},
                {"version":"26.60.13"},{"version":"26.60.12","games":{"client":[]}}]}"#,
        );
        assert_eq!(targets.get(&version_key("v26.60.14")).unwrap(), "1.26.60");
        assert_eq!(targets.len(), 1);
        assert!(parse_minecraft_targets("<html>").is_empty());
    }

    #[test]
    fn a_pinned_version_is_not_updated() {
        let dir = tempfile::tempdir().unwrap();
        record_install(dir.path(), "v1", true).unwrap();
        assert!(is_pinned(dir.path()));
        assert!(reports_up_to_date("v1", Some("v2"), is_pinned(dir.path())));
        assert!(reports_up_to_date("v1", None, is_pinned(dir.path())));

        record_install(dir.path(), "v2", false).unwrap();
        assert!(!is_pinned(dir.path()));
        assert!(!reports_up_to_date("v2", Some("v3"), is_pinned(dir.path())));
        assert!(!reports_up_to_date("v2", None, is_pinned(dir.path())));

        // A pin for a version that is no longer installed does not count.
        record_install(dir.path(), "v1", true).unwrap();
        std::fs::write(dir.path().join(VERSION_FILE), "v5").unwrap();
        assert!(!is_pinned(dir.path()));
    }

    #[test]
    fn mod_dlls_are_never_taken_for_the_loader() {
        let dir = tempfile::tempdir().unwrap();
        let mods = dir.path().join("plugins").join("LaminaExtras");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("LaminaExtras.dll"), b"").unwrap();
        assert!(find_loader_dll(dir.path()).is_none());
        std::fs::write(dir.path().join("LeviLamina.dll"), b"").unwrap();
        let found = find_loader_dll(dir.path()).unwrap();
        assert_eq!(found.file_name().unwrap(), "LeviLamina.dll");
    }
}
