//! Background update checks for the third-party clients: Latite, Flarial,
//! OderSo, LeviLamina and Horizon.
//!
//! Each client has a "version" string. For GitHub-released clients that is the
//! release tag. For Flarial it is the published DLL hash. For OderSo it is the
//! newest DLL's name and git blob sha. The version we last installed is kept
//! in a small JSON sidecar, so an update is "latest differs from installed".
//!
//! Network calls go through `github::get_text_cached` (5-minute TTL) so
//! repeated polls don't hit GitHub's unauthenticated rate limit.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::error::Result;

pub const LATITE: &str = "latite";
pub const FLARIAL: &str = "flarial";
pub const ODERSO: &str = "oderso";
pub const LEVILAMINA: &str = "levilamina";
pub const HORIZON: &str = "horizon";

pub const ALL_CLIENTS: &[&str] = &[LATITE, FLARIAL, ODERSO, LEVILAMINA, HORIZON];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientUpdateInfo {
    pub client: String,
    pub installed: Option<String>,
    pub latest: Option<String>,
    pub update_available: bool,
    /// Set when the latest version could not be fetched. The other fields
    /// are then best-effort, and the UI should show "couldn't check" rather
    /// than "up to date".
    pub error: Option<String>,
}

/// Pure decision: an update exists only when both versions are known and
/// differ. A client with no recorded install is never flagged as outdated.
pub fn is_update_available(installed: Option<&str>, latest: Option<&str>) -> bool {
    match (installed, latest) {
        (Some(i), Some(l)) => !i.is_empty() && !l.is_empty() && i != l,
        _ => false,
    }
}

/// Reads the recorded version of `client` from the sidecar JSON.
/// A missing or unreadable sidecar counts as "nothing recorded".
pub fn recorded_version(sidecar: &Path, client: &str) -> Option<String> {
    read_map(sidecar).remove(client)
}

/// Records the version installed for `client`. The sidecar is written to a
/// temp file and renamed, so a crash mid-write can't leave it half-written.
pub fn record_version(sidecar: &Path, client: &str, version: &str) -> Result<()> {
    let mut map = read_map(sidecar);
    map.insert(client.to_string(), version.to_string());
    if let Some(parent) = sidecar.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = sidecar.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(&map)?)?;
    fs::rename(&tmp, sidecar)?;
    Ok(())
}

fn read_map(sidecar: &Path) -> BTreeMap<String, String> {
    fs::read(sidecar)
        .ok()
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .unwrap_or_default()
}

/// Fetches the newest published version of one client.
pub async fn latest_version(http: &Client, client: &str) -> Result<String> {
    match client {
        LATITE => {
            let versions = crate::latite::list_versions(http).await?;
            versions
                .first()
                .map(|v| v.tag.clone())
                .ok_or_else(|| crate::error::ClientsError::NotFound("no Latite releases".into()))
        }
        FLARIAL => crate::flarial::fetch_remote_hash(http).await,
        ODERSO => {
            let dlls = crate::oderso::list_dlls(http).await?;
            dlls.first()
                .map(|d| format!("{}@{}", d.name, d.sha))
                .ok_or_else(|| crate::error::ClientsError::NotFound("no OderSo DLLs".into()))
        }
        LEVILAMINA => Ok(crate::levilamina::fetch_latest_release(http).await?.tag),
        HORIZON => {
            let body = crate::github::get_text_cached(
                http,
                crate::horizon::RELEASES_LIST_API_URL,
            )
            .await?;
            let releases = crate::horizon::parse_releases(&body)?;
            releases
                .first()
                .and_then(|r| r.published_at.clone().or_else(|| Some(r.tag_name.clone())))
                .ok_or_else(|| crate::error::ClientsError::NotFound("no Horizon releases".into()))
        }
        other => Err(crate::error::ClientsError::InvalidInput(format!(
            "unknown client {other}"
        ))),
    }
}

/// Builds the status for one client from its recorded and latest versions.
/// A failed fetch still returns a row, with `error` set, so one bad client
/// never hides the others.
pub async fn check_client(http: &Client, sidecar: &Path, client: &str) -> ClientUpdateInfo {
    let installed = recorded_version(sidecar, client);
    match latest_version(http, client).await {
        Ok(latest) => ClientUpdateInfo {
            client: client.to_string(),
            update_available: is_update_available(installed.as_deref(), Some(&latest)),
            installed,
            latest: Some(latest),
            error: None,
        },
        Err(e) => ClientUpdateInfo {
            client: client.to_string(),
            installed,
            latest: None,
            update_available: false,
            error: Some(e.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_only_when_both_known_and_different() {
        assert!(is_update_available(Some("1.0"), Some("1.1")));
        assert!(!is_update_available(Some("1.1"), Some("1.1")));
        assert!(!is_update_available(None, Some("1.1")));
        assert!(!is_update_available(Some("1.0"), None));
        assert!(!is_update_available(Some(""), Some("1.1")));
    }

    #[test]
    fn record_and_read_back_per_client() {
        let t = tempfile::tempdir().unwrap();
        let side = t.path().join("versions.json");
        assert_eq!(recorded_version(&side, LATITE), None);

        record_version(&side, LATITE, "v1.2").unwrap();
        record_version(&side, FLARIAL, "abc").unwrap();
        record_version(&side, LATITE, "v1.3").unwrap();

        assert_eq!(recorded_version(&side, LATITE).as_deref(), Some("v1.3"));
        assert_eq!(recorded_version(&side, FLARIAL).as_deref(), Some("abc"));
        assert_eq!(recorded_version(&side, HORIZON), None);
    }

    #[test]
    fn corrupt_sidecar_reads_as_empty() {
        let t = tempfile::tempdir().unwrap();
        let side = t.path().join("versions.json");
        fs::write(&side, b"{not json").unwrap();
        assert_eq!(recorded_version(&side, LATITE), None);
    }
}
