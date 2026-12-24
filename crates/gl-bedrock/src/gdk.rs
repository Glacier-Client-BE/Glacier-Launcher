//! The community GDK unpack archive — port of `Services/GdkArchiveService.cs`.
//!
//! Microsoft's own appx / Windows-Update channel stops at **1.21.120**: after
//! the GDK move, newer Bedrock builds were never published there. Without this
//! source the version browser simply cannot offer 1.26 / v26 and up, which is
//! why the MC Versions panel says so in its info popover.
//!
//! Entries here are third-party mirrors, not a Microsoft endpoint. Each asset
//! carries a published SHA-256 which the download path verifies, and rows
//! sourced this way are marked `GDK` in the UI so the distinction is visible
//! to the user rather than hidden.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read as _;
use std::path::Path;
use std::sync::Mutex;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::{BedrockError, IoContext, Result};
use crate::wu::{self, WuVersion};

const REPO: &str = "bubbles-wow/mcbe-gdk-unpack-archive";
const API_URL: &str =
    "https://api.github.com/repos/bubbles-wow/mcbe-gdk-unpack-archive/releases?per_page=100";

/// Marker written into [`WuVersion::source`] for entries from this archive.
pub const SOURCE: &str = "gdk";

/// Matches the release assets this archive publishes, e.g.
/// `Microsoft.MinecraftUWP_1.21.0.3_x64__8wekyb3d8bbwe.zip`. Port of
/// `GdkArchiveService.AssetRegex`; written by hand rather than with a regex
/// crate, since the pattern is fixed and this avoids a dependency.
///
/// Returns `(family, version)` where family is `MinecraftUWP` or
/// `MinecraftWindowsBeta`.
fn parse_asset_name(name: &str) -> Option<(&'static str, String)> {
    let rest = name.strip_prefix("Microsoft.")?;
    let (family, rest) = strip_prefix_ci(rest, "MinecraftUWP_")
        .map(|r| ("MinecraftUWP", r))
        .or_else(|| {
            strip_prefix_ci(rest, "MinecraftWindowsBeta_").map(|r| ("MinecraftWindowsBeta", r))
        })?;

    let rest = strip_suffix_ci(rest, "_x64__8wekyb3d8bbwe.zip")?;

    // Exactly four dot-separated numeric parts.
    let parts: Vec<&str> = rest.split('.').collect();
    if parts.len() != 4
        || !parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    Some((family, rest.to_string()))
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

fn strip_suffix_ci<'a>(s: &'a str, suffix: &str) -> Option<&'a str> {
    if s.len() >= suffix.len() && s[s.len() - suffix.len()..].eq_ignore_ascii_case(suffix) {
        Some(&s[..s.len() - suffix.len()])
    } else {
        None
    }
}

/// LiteLDev's `minecraft-windows-gdk-version-db`, the same list CopperGolem
/// reads. Tried in this order; the first reachable mirror wins. Direct GitHub
/// raw is last because it is blocked in some regions.
pub const HISTORICAL_URLS: [&str; 5] = [
    "https://fastly.jsdelivr.net/gh/LiteLDev/minecraft-windows-gdk-version-db@main/historical_versions.json",
    "https://cdn.jsdelivr.net/gh/LiteLDev/minecraft-windows-gdk-version-db@main/historical_versions.json",
    "https://gh-proxy.com/https://raw.githubusercontent.com/LiteLDev/minecraft-windows-gdk-version-db/refs/heads/main/historical_versions.json",
    "https://ghproxy.cn/https://raw.githubusercontent.com/LiteLDev/minecraft-windows-gdk-version-db/refs/heads/main/historical_versions.json",
    "https://raw.githubusercontent.com/LiteLDev/minecraft-windows-gdk-version-db/refs/heads/main/historical_versions.json",
];

/// Other addresses of a listed build, by the address the row carries. Kept here
/// rather than on the row, so the window can't name addresses of its own.
static MIRRORS: Mutex<BTreeMap<String, Vec<String>>> = Mutex::new(BTreeMap::new());

/// The other https addresses the list offered for this build's file. Empty when
/// there is only one.
pub fn mirror_addresses(version: &WuVersion) -> Vec<String> {
    MIRRORS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&version.download_url)
        .cloned()
        .unwrap_or_default()
}

fn is_https(url: &str) -> bool {
    url.to_ascii_lowercase().starts_with("https://")
}

/// Picks the address a row carries (https first) and remembers the other https
/// ones. `urls` must all be the same file.
fn pick_address(urls: &[&str]) -> Option<String> {
    let primary = urls
        .iter()
        .find(|u| is_https(u))
        .or_else(|| urls.first())?
        .to_string();
    let others: Vec<String> = urls
        .iter()
        .filter(|u| is_https(u) && **u != primary)
        .map(|u| u.to_string())
        .collect();
    if !others.is_empty() {
        MIRRORS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(primary.clone(), others);
    }
    Some(primary)
}

/// Lists GDK builds from every source: the LiteLDev mirror list first (no API
/// rate limit), then the GitHub archive. Either one may fail; the call only
/// errors when both do. The merge in the caller keeps the later entry for a
/// build that appears in both, so the archive's published SHA-256 wins.
pub async fn list_versions(client: &reqwest::Client) -> Result<Vec<WuVersion>> {
    let mut out = fetch_historical(client).await.unwrap_or_default();
    match fetch_archive_api(client).await {
        Ok(v) => out.extend(v),
        Err(e) if out.is_empty() => return Err(e),
        Err(_) => {}
    }
    Ok(out)
}

async fn fetch_historical(client: &reqwest::Client) -> Result<Vec<WuVersion>> {
    let mut last = String::from("no mirror tried");
    for url in HISTORICAL_URLS {
        match client
            .get(url)
            .header("User-Agent", "GlacierLauncher")
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => match resp.text().await {
                Ok(body) => return parse_historical(&body),
                Err(e) => last = e.to_string(),
            },
            Ok(resp) => last = format!("HTTP {}", resp.status()),
            Err(e) => last = e.to_string(),
        }
    }
    Err(BedrockError::Wu(format!(
        "GDK version DB unreachable on all mirrors: {last}"
    )))
}

/// Parses LiteLDev's `historical_versions.json`. Each entry carries a version
/// label (e.g. `Release 1.21.100.2`) and direct CDN URLs. Entries without a
/// four-part version or a URL are skipped.
pub fn parse_historical(body: &str) -> Result<Vec<WuVersion>> {
    let root: Value = serde_json::from_str(body)?;
    let mut out = Vec::new();
    for (key, channel) in [
        ("releaseVersions", "Release"),
        ("previewVersions", "Preview"),
    ] {
        let Some(entries) = root.get(key).and_then(Value::as_array) else {
            continue;
        };
        for entry in entries {
            let label = entry
                .get("version")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let Some(number) = label.split_whitespace().last() else {
                continue;
            };
            if !is_four_part_numeric(number) {
                continue;
            }
            let urls: Vec<&str> = entry
                .get("urls")
                .and_then(Value::as_array)
                .map(|urls| urls.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let Some(url) = pick_address(&urls) else {
                continue;
            };
            out.push(WuVersion {
                version: number.to_string(),
                update_id: String::new(),
                package_name: url.rsplit('/').next().unwrap_or_default().to_string(),
                size_bytes: 0,
                channel: channel.to_string(),
                source: SOURCE.to_string(),
                friendly_version: label.to_string(),
                download_url: url,
                sha256: String::new(),
            });
        }
    }
    Ok(out)
}

fn is_four_part_numeric(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 4
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// The GitHub archive's releases API. Port of `GdkArchiveService.GetVersionsAsync`.
async fn fetch_archive_api(client: &reqwest::Client) -> Result<Vec<WuVersion>> {
    let body = client
        .get(API_URL)
        .header("User-Agent", "GlacierLauncher")
        .send()
        .await
        .map_err(|e| BedrockError::Wu(e.to_string()))?
        .text()
        .await
        .map_err(|e| BedrockError::Wu(e.to_string()))?;
    parse_releases(&body)
}

/// Split out from the network call so the asset filtering and field mapping
/// are testable against a captured payload.
pub fn parse_releases(body: &str) -> Result<Vec<WuVersion>> {
    let root: Value = serde_json::from_str(body)?;
    let Some(releases) = root.as_array() else {
        // A non-array body is GitHub reporting an error (rate limit, etc.).
        // The C# returns an empty list here rather than throwing.
        return Ok(Vec::new());
    };

    let mut out = Vec::new();
    for release in releases {
        if release.get("draft").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let tag = release
            .get("tag_name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if tag.is_empty() {
            continue;
        }
        let Some(assets) = release.get("assets").and_then(Value::as_array) else {
            continue;
        };

        for asset in assets {
            let name = asset
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let Some((family, version)) = parse_asset_name(name) else {
                continue;
            };
            let url = asset
                .get("browser_download_url")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if url.is_empty() {
                continue;
            }

            // GitHub reports the digest as `sha256:<hex>`; anything else (or a
            // missing digest) means we have nothing to verify against.
            let digest = asset
                .get("digest")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let sha256 = strip_prefix_ci(digest, "sha256:")
                .unwrap_or_default()
                .to_string();

            out.push(WuVersion {
                version,
                update_id: String::new(),
                package_name: name.to_string(),
                size_bytes: asset.get("size").and_then(Value::as_u64).unwrap_or(0),
                channel: if family.eq_ignore_ascii_case("MinecraftWindowsBeta") {
                    "Preview".to_string()
                } else {
                    "Release".to_string()
                },
                source: SOURCE.to_string(),
                friendly_version: tag.to_string(),
                download_url: url.to_string(),
                sha256,
            });
        }
    }
    Ok(out)
}

/// Why a listed build cannot be installed, in words for the user, or `None`
/// when it can. The list and the download command both ask here, so a row never
/// offers a download that would be refused.
pub fn install_block(version: &WuVersion) -> Option<&'static str> {
    if !version.source.eq_ignore_ascii_case(SOURCE) {
        return None;
    }
    let url = version.download_url.to_ascii_lowercase();
    if url.ends_with(".msixvc") {
        Some("Newer Microsoft package type that can't be unpacked here. Get it from the Microsoft Store.")
    } else if !url.starts_with("https://") {
        Some("No secure download link is available.")
    } else if require_sha256(version).is_err() {
        Some("No checksum was published, so the download can't be verified.")
    } else {
        None
    }
}

/// Returns the published SHA-256 for a GDK entry, lowercased, or refuses. An
/// entry without a well-formed digest cannot be verified, so it must not be
/// installed. Stricter than `gl_download`, which skips any digest that starts
/// with `0000`.
pub fn require_sha256(version: &WuVersion) -> Result<String> {
    let digest = version.sha256.trim().to_ascii_lowercase();
    if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(BedrockError::Wu(format!(
            "The GDK archive published no usable SHA-256 for {}, so the download cannot be verified. Nothing was installed.",
            version.version
        )));
    }
    Ok(digest)
}

/// Hashes a downloaded GDK archive and unpacks it into `dest_dir` only when the
/// digest matches `expected_sha256`. On mismatch nothing is extracted. The
/// unpack reuses `wu::extract_appx`, since the archive holds the same
/// `AppxManifest.xml` package layout as a Windows Update `.appx`.
pub fn verify_and_extract(archive: &Path, expected_sha256: &str, dest_dir: &Path) -> Result<()> {
    let mut file = File::open(archive).ctx(archive)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf).ctx(archive)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual = hex::encode(hasher.finalize());
    if !actual.eq_ignore_ascii_case(expected_sha256) {
        return Err(BedrockError::Wu(format!(
            "SHA-256 mismatch for the GDK archive (expected {expected_sha256}, got {actual}). Refusing to install it."
        )));
    }
    wu::extract_appx(archive, dest_dir)
}

/// The repo these builds are mirrored from, for anything that wants to name
/// the source to the user.
pub fn repo() -> &'static str {
    REPO
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_verifiable_unpackable_builds_are_installable() {
        // Trimmed from historical_versions.json: MSIXVC over http, no digest.
        let listed = parse_historical(
            r#"{"previewVersions":[],"releaseVersions":[{"version":"Release 1.21.120.4",
                "urls":["http://assets1.xboxlive.com/x/Microsoft.MinecraftUWP_1.21.12004.0_x64__8wekyb3d8bbwe.msixvc"]}]}"#,
        )
        .unwrap();
        assert!(install_block(&listed[0]).unwrap().contains("Store"));

        let mut zip = WuVersion {
            source: SOURCE.into(),
            download_url: "https://example.invalid/a.zip".into(),
            sha256: "ab".repeat(32),
            ..Default::default()
        };
        assert_eq!(install_block(&zip), None);
        zip.sha256.clear();
        assert!(install_block(&zip).is_some());
        // Windows Update entries carry neither a URL nor a digest.
        assert_eq!(install_block(&WuVersion::default()), None);
    }

    #[test]
    fn https_is_preferred_and_only_https_addresses_become_mirrors() {
        let listed = parse_historical(
            r#"{"releaseVersions":[{"version":"Release 1.2.3.4","urls":[
                "http://a.invalid/m.zip","https://b.invalid/m.zip",
                "http://c.invalid/m.zip","https://d.invalid/m.zip"]}]}"#,
        )
        .unwrap();
        assert_eq!(listed[0].download_url, "https://b.invalid/m.zip");
        assert_eq!(mirror_addresses(&listed[0]), ["https://d.invalid/m.zip"]);
        assert!(mirror_addresses(&WuVersion::default()).is_empty());
    }

    #[test]
    fn accepts_the_two_published_asset_families() {
        assert_eq!(
            parse_asset_name("Microsoft.MinecraftUWP_1.21.0.3_x64__8wekyb3d8bbwe.zip"),
            Some(("MinecraftUWP", "1.21.0.3".to_string()))
        );
        assert_eq!(
            parse_asset_name("Microsoft.MinecraftWindowsBeta_1.26.40.1_x64__8wekyb3d8bbwe.zip"),
            Some(("MinecraftWindowsBeta", "1.26.40.1".to_string()))
        );
    }

    #[test]
    fn asset_matching_is_case_insensitive_like_the_regex() {
        assert!(
            parse_asset_name("Microsoft.MINECRAFTUWP_1.21.0.3_X64__8WEKYB3D8BBWE.ZIP").is_some()
        );
    }

    #[test]
    fn rejects_anything_that_is_not_a_package_asset() {
        for bad in [
            "README.md",
            "Microsoft.MinecraftUWP_1.21.0.3_x86__8wekyb3d8bbwe.zip",
            "Microsoft.MinecraftUWP_1.21.0.3_x64__8wekyb3d8bbwe.appx",
            "Microsoft.SomethingElse_1.21.0.3_x64__8wekyb3d8bbwe.zip",
            // three parts, not four
            "Microsoft.MinecraftUWP_1.21.0_x64__8wekyb3d8bbwe.zip",
            // non-numeric part
            "Microsoft.MinecraftUWP_1.21.0.beta_x64__8wekyb3d8bbwe.zip",
        ] {
            assert!(parse_asset_name(bad).is_none(), "should reject {bad}");
        }
    }

    #[test]
    fn maps_release_fields_and_skips_drafts() {
        let body = r#"[
          {
            "draft": true,
            "tag_name": "skipme",
            "assets": [{"name":"Microsoft.MinecraftUWP_1.21.0.3_x64__8wekyb3d8bbwe.zip",
                        "browser_download_url":"https://example.invalid/a.zip","size":10,
                        "digest":"sha256:aaaa"}]
          },
          {
            "tag_name": "v1.26.40",
            "assets": [
              {"name":"Microsoft.MinecraftWindowsBeta_1.26.40.1_x64__8wekyb3d8bbwe.zip",
               "browser_download_url":"https://example.invalid/b.zip","size":1234,
               "digest":"sha256:deadbeef"},
              {"name":"notes.txt","browser_download_url":"https://example.invalid/n.txt","size":1}
            ]
          }
        ]"#;
        let out = parse_releases(body).unwrap();
        assert_eq!(out.len(), 1, "drafts and non-package assets are skipped");
        let v = &out[0];
        assert_eq!(v.version, "1.26.40.1");
        assert_eq!(v.friendly_version, "v1.26.40");
        assert_eq!(v.channel, "Preview");
        assert_eq!(v.source, SOURCE);
        assert_eq!(v.download_url, "https://example.invalid/b.zip");
        assert_eq!(v.sha256, "deadbeef");
        assert_eq!(v.size_bytes, 1234);
        assert!(
            v.update_id.is_empty(),
            "GDK entries have no Windows Update id"
        );
    }

    #[test]
    fn a_missing_or_odd_digest_yields_no_hash_rather_than_a_bad_one() {
        let body = r#"[{"tag_name":"t","assets":[
            {"name":"Microsoft.MinecraftUWP_1.21.0.3_x64__8wekyb3d8bbwe.zip",
             "browser_download_url":"https://example.invalid/a.zip","size":1,"digest":"md5:xyz"}
        ]}]"#;
        let out = parse_releases(body).unwrap();
        assert_eq!(out.len(), 1);
        assert!(
            out[0].sha256.is_empty(),
            "a non-sha256 digest must not be treated as one"
        );
    }

    #[test]
    fn an_error_body_is_an_empty_list_not_a_failure() {
        // GitHub answers rate limiting with an object, not an array.
        let out = parse_releases(r#"{"message":"API rate limit exceeded"}"#).unwrap();
        assert!(out.is_empty());
    }

    #[test]
    fn an_asset_without_a_download_url_is_skipped() {
        let body = r#"[{"tag_name":"t","assets":[
            {"name":"Microsoft.MinecraftUWP_1.21.0.3_x64__8wekyb3d8bbwe.zip","size":1}
        ]}]"#;
        assert!(parse_releases(body).unwrap().is_empty());
    }
}
