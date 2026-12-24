//! Ported from `FlarialService.cs`: fetches the expected SHA-256 hash for
//! the Flarial client DLL and verifies a local copy against it.
//!
//! TODO(feature 25, client config profile switching): skipped here. This
//! module (and the rest of gl-clients) has no record of where Flarial (or
//! any other client) keeps its own settings/config file on disk — nothing
//! in this codebase names a real path, and guessing one and shipping
//! save/restore against it risks silently corrupting or missing the user's
//! actual config. Implement this once a verified config path is confirmed
//! (e.g. from the client's own docs) rather than fabricating one.

use reqwest::Client;
use serde_json::Value;

use crate::error::{ClientsError, Result};
use crate::hash;

pub const DOWNLOAD_URL: &str = "https://cdn.flarial.xyz/dll/latest.dll";
pub const HASHES_URL: &str = "https://cdn.flarial.xyz/dll_hashes.json";
pub const HASH_KEY: &str = "Release";
pub const FILE_NAME: &str = "Flarial.Client.Release.dll";

/// The Minecraft versions the current client works with, kept by Flarial.
pub const SUPPORTED_URL: &str = "https://cdn.flarial.xyz/launcher/Versions.json";

/// `supported` is the list from [`SUPPORTED_URL`], `installed` a package
/// version such as `1.26.7101.0`. The list goes by tens: `1.26.70` covers
/// 1.26.71 too. `None` when either can't be read.
pub fn supports(supported: &str, installed: &str) -> Option<bool> {
    let list: Vec<String> = serde_json::from_str(supported).ok()?;
    let tens = |version: &str, packed: bool| {
        let mut parts = version.split('.').map(|p| p.parse::<u32>().ok());
        let (major, minor, build) = (parts.next()??, parts.next()??, parts.next()??);
        let build = if packed { build / 100 } else { build };
        Some((major, minor, build / 10))
    };
    let mine = tens(installed, true)?;
    let known: Vec<_> = list.iter().filter_map(|v| tens(v, false)).collect();
    (!known.is_empty()).then(|| known.contains(&mine))
}

/// Fetches `dll_hashes.json` and extracts the `"Release"` hash. Mirrors
/// `FlarialService.GetRemoteHashAsync`.
pub async fn fetch_remote_hash(http: &Client) -> Result<String> {
    let body = http.get(HASHES_URL).send().await?.text().await?;
    parse_remote_hash(&body)
}

/// Parses the `dll_hashes.json` body without a network round trip, so the
/// extraction logic is unit-testable against fixtures.
pub fn parse_remote_hash(body: &str) -> Result<String> {
    let root: Value = serde_json::from_str(body).map_err(ClientsError::from)?;
    root.get(HASH_KEY)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| {
            ClientsError::NotFound(format!("\"{HASH_KEY}\" key missing from dll_hashes.json"))
        })
}

/// Computes the local DLL's SHA-256 hash. Mirrors
/// `FlarialService.GetLocalHashAsync`, except errors are surfaced instead
/// of being swallowed into an empty string — callers wanting the old
/// "silently not up to date" behavior can treat any `Err` as not-up-to-date.
pub fn local_hash(dll_path: &std::path::Path) -> Result<String> {
    hash::sha256_hex_file(dll_path)
}

/// Compares a local hash against the remote expected hash, case-insensitive
/// (matches `FlarialService.IsUpToDateAsync`'s `OrdinalIgnoreCase` compare).
pub fn is_up_to_date(local_hash: &str, remote_hash: &str) -> bool {
    hash::hashes_equal(local_hash, remote_hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_release_hash_from_fixture() {
        let json = r#"{"Release":"AABBCCDDEEFF00112233445566778899AABBCCDDEEFF00112233445566778899","Beta":"1122"}"#;
        let hash = parse_remote_hash(json).unwrap();
        assert_eq!(
            hash,
            "AABBCCDDEEFF00112233445566778899AABBCCDDEEFF00112233445566778899"
        );
    }

    #[test]
    fn supported_versions_go_by_tens() {
        let list = r#"["1.26.50", "1.26.60", "1.26.70"]"#;
        assert_eq!(supports(list, "1.26.7101.0"), Some(true));
        assert_eq!(supports(list, "1.26.4002.0"), Some(false));
        assert_eq!(supports(list, "1.27.7000.0"), Some(false));
        assert_eq!(supports("[]", "1.26.7101.0"), None);
        assert_eq!(supports("<html>", "1.26.7101.0"), None);
        assert_eq!(supports(list, ""), None);
    }

    #[test]
    fn missing_release_key_is_an_error() {
        let json = r#"{"Beta":"1122"}"#;
        assert!(parse_remote_hash(json).is_err());
    }

    #[test]
    fn up_to_date_comparison_is_case_insensitive() {
        assert!(is_up_to_date("abcd1234", "ABCD1234"));
        assert!(!is_up_to_date("abcd1234", "ffff0000"));
    }

    #[test]
    fn local_hash_matches_known_file_contents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        std::fs::write(&path, b"abc").unwrap();
        let h = local_hash(&path).unwrap();
        assert_eq!(
            h,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
