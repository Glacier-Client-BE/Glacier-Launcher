//! Launcher self-update (AutoUpdateService.cs port / tauri-plugin-updater integration)

mod cache;
mod error;
mod models;
mod releases;
mod version;

pub use cache::{CachedResponse, GitHubApiCache, FRESH_TTL};
pub use error::{Result, UpdateError};
pub use models::{GitHubAsset, GitHubRelease, LauncherRelease, LauncherUpdateInfo};
pub use releases::{pick_asset, pick_update, recent_releases, UpdateChecker};
pub use version::{is_newer_version, normalize_tag};
