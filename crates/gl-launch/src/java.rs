//! Full Java Edition launch orchestration: resolve a runnable `javaw.exe`,
//! resolve auth values, build the classpath/args (via `gl_java::launcher`),
//! and spawn the process with piped stdout/stderr.
//!
//! Deviations from `Services/JavaGameLauncher.cs`:
//! - Missing libraries are not installed here; the Tauri command layer
//!   repairs them before calling [`launch`].
//! - Live MSA token refresh on launch (`XboxProfileService.RefreshProfileAsync`)
//!   IS now wired, one layer up: `src-tauri/src/commands/launch.rs`'s
//!   `resolve_java_auth` proactively refreshes via `gl_auth::refresh` when
//!   the cached token is expired or within `gl_auth::PROACTIVE_REFRESH_BUFFER_SECS`
//!   of expiring (matching NoRiskClient's 12h buffer), persisting the result
//!   back to settings. This crate itself still only receives the final
//!   resolved `ResolvedAuth` — it has no settings/auth dependency of its own,
//!   by design (see `ResolvedAuth`'s own doc comment below).

use crate::error::{LaunchError, Result};
pub use gl_java::launcher::LaunchOptions;
use gl_java::launcher::{self as jl, AuthValues};
use gl_java::JavaSearch;
use std::path::PathBuf;
use tokio::process::Child;

/// Everything the caller (a Tauri command) must supply to launch a Java
/// instance. Mirrors the settings/instance fields `JavaGameLauncher` reads.
#[derive(Debug, Clone)]
pub struct JavaLaunchRequest {
    pub version_id: String,
    /// `.minecraft`-shaped directory holding `versions/`, `libraries/` and
    /// `assets/` (mirrors `MinecraftDir`). For Glacier-managed instances this
    /// is the shared Java root every install command writes into.
    pub mc_dir: PathBuf,
    /// The game's working directory (`--gameDir`): where saves, mods, config
    /// and screenshots live. Equals `mc_dir` for a self-contained
    /// `.minecraft`, or the instance's own folder for a managed instance.
    pub game_dir: PathBuf,
    /// Explicit runtime path from Settings → Java Runtime, if set.
    pub explicit_java_path: Option<PathBuf>,
    /// Root under which bundled runtimes may already exist (`<mcDir>/runtime`).
    pub bundled_runtime_root: PathBuf,
    /// Glacier's runtime folders; a missing Java is downloaded into the
    /// first (see `gl_java::JavaSearch`).
    pub runtime_roots: Vec<PathBuf>,
    pub options: LaunchOptions,
    pub auth: ResolvedAuth,
    /// Extra raw game-side args appended after the version's own (e.g. from
    /// `InstanceSettings::extra_game_args`). Empty by default.
    #[allow(clippy::struct_field_names)]
    pub extra_game_args: Vec<String>,
}

/// Pre-resolved auth values — the caller (Tauri command layer, which has
/// access to `LauncherSettings`) decides offline vs. cached-MSA-token, since
/// this crate has no settings/auth dependency of its own.
#[derive(Debug, Clone)]
pub enum ResolvedAuth {
    Offline {
        username: String,
    },
    Msa {
        username: String,
        uuid: String,
        access_token: String,
    },
}

impl ResolvedAuth {
    fn into_auth_values(self) -> AuthValues {
        match self {
            ResolvedAuth::Offline { username } => {
                let name = if username.trim().is_empty() {
                    "Player".to_string()
                } else {
                    username
                };
                let uuid = jl::offline_uuid(&name);
                AuthValues {
                    name,
                    uuid,
                    access_token: "0".to_string(),
                    user_type: "legacy".to_string(),
                }
            }
            ResolvedAuth::Msa {
                username,
                uuid,
                access_token,
            } => AuthValues {
                name: username,
                uuid,
                access_token,
                user_type: "msa".to_string(),
            },
        }
    }
}

pub struct LaunchedJava {
    pub child: Child,
    pub pid: u32,
    /// Sanitised (auth-token-redacted) command line, for display in the live
    /// console window. Mirrors `SanitiseForLog`.
    pub command_line: String,
}

/// Runs the full pipeline and spawns the process. Does not track/lock the
/// instance or persist "last used version" — the Tauri command layer (which
/// owns `AppState`) does that, mirroring how `AcquireInstanceLock` /
/// `_instances.SetActiveVersion` live in the caller in the C# original too.
///
/// `log` receives `(stream, line)` messages for the launch console.
pub async fn launch(
    req: JavaLaunchRequest,
    mut log: impl FnMut(&str, String) + Send,
) -> Result<LaunchedJava> {
    let version_dir = req.mc_dir.join("versions").join(&req.version_id);
    let json_path = version_dir.join(format!("{}.json", req.version_id));
    if !json_path.is_file() {
        return Err(LaunchError::VersionNotInstalled(req.version_id.clone()));
    }

    let profile = jl::read_version_profile(&req.version_id, &req.mc_dir)?;

    let classpath = jl::build_classpath(&profile);
    if classpath.is_empty() {
        return Err(LaunchError::NoClasspath);
    }
    let missing = jl::missing_classpath_files(&profile, &req.mc_dir);
    if !missing.is_empty() {
        return Err(LaunchError::MissingLibraries {
            count: missing.len(),
            first: missing[0].display().to_string(),
        });
    }

    let search = JavaSearch {
        explicit: req.explicit_java_path.clone(),
        runtimes_roots: req.runtime_roots.clone(),
        bundled_root: Some(req.bundled_runtime_root.clone()),
        required_major: gl_java::required_major(&profile),
    };
    let java = gl_java::ensure_java(&search, |line: &str| log("info", line.to_string())).await?;
    if let Some(warning) = java.warning {
        log("warn", warning);
    }
    if let Some(note) = jl::quick_join_args(&profile, &req.options).1 {
        log("warn", note);
    }
    let javaw = java.javaw;

    let jvm_args = jl::build_jvm_args(
        &profile,
        &req.mc_dir,
        &req.version_id,
        java.major,
        &req.options,
    )?;
    let auth = req.auth.clone_for_log();
    let mut game_args = jl::build_game_args(
        &profile,
        &req.game_dir,
        &req.version_id,
        &auth,
        &req.options,
    );
    game_args.extend(req.extra_game_args.iter().cloned());

    let command_line = sanitise(
        &jl::render_command_line(
            &javaw,
            &jvm_args,
            &classpath,
            &profile.main_class,
            &game_args,
        ),
        &auth.access_token,
    );

    let child = jl::spawn(
        &javaw,
        &jvm_args,
        &classpath,
        &profile.main_class,
        &game_args,
        &req.game_dir,
    )?;

    let pid = child
        .id()
        .ok_or_else(|| LaunchError::Other("java process exited immediately after spawn".into()))?;

    Ok(LaunchedJava {
        child,
        pid,
        command_line,
    })
}

impl ResolvedAuth {
    fn clone_for_log(&self) -> AuthValues {
        self.clone().into_auth_values()
    }
}

fn sanitise(args: &str, access_token: &str) -> String {
    if access_token.is_empty() || access_token == "0" {
        args.to_string()
    } else {
        args.replace(access_token, "<access-token>")
    }
}
