//! The one place that picks the Java runtime a launch uses, shared by the
//! launch pipeline (`gl_launch::java`) and the pre-launch check.

use crate::error::{JavaError, Result};
use crate::launcher::{detect_java_major, VersionProfile};
use crate::runtime_download::{find_first_named, RuntimeDownloadService};
use std::path::{Path, PathBuf};

/// Start of the error shown when no Java can be had. Callers that rewrite
/// errors into generic hints keep messages starting with this as they are.
pub const JAVA_UNAVAILABLE_PREFIX: &str = "Minecraft needs Java";

#[derive(Debug, Clone, Default)]
pub struct JavaSearch {
    /// The `javaw.exe` the player chose, if any. It wins whenever it exists.
    pub explicit: Option<PathBuf>,
    /// Glacier's runtime folders. New downloads go into the first one; the
    /// others are only searched.
    pub runtimes_roots: Vec<PathBuf>,
    /// `<mcDir>/runtime`, where the official launcher keeps its components.
    pub bundled_root: Option<PathBuf>,
    pub required_major: u32,
}

#[derive(Debug, Clone)]
pub struct ResolvedJava {
    pub javaw: PathBuf,
    /// 0 when the version of a player-chosen runtime can't be told.
    pub major: i32,
    /// Something the player should read in the launch console.
    pub warning: Option<String>,
}

/// The Java version `profile` needs: what its JSON says, else the bracket for
/// its Minecraft version.
pub fn required_major(profile: &VersionProfile) -> u32 {
    profile
        .min_java_major
        .parse::<u32>()
        .ok()
        .filter(|major| *major > 0)
        .unwrap_or_else(|| crate::mod_loader::required_java_major(&profile.jar_version_id))
}

/// Java 8 era Minecraft (old Forge, LaunchWrapper) breaks on anything newer,
/// so it needs exactly 8. From 16 on, a newer Java also works.
pub fn is_compatible(major: i32, required: u32) -> bool {
    match u32::try_from(major) {
        Ok(0) | Err(_) => false,
        Ok(major) if required <= 8 => major == 8,
        Ok(major) => major >= required,
    }
}

/// Finds an installed runtime. `None` means one has to be downloaded.
pub fn resolve_java(search: &JavaSearch) -> Option<ResolvedJava> {
    resolve_from(search, system_candidates)
}

fn resolve_from(
    search: &JavaSearch,
    system: impl FnOnce() -> Vec<PathBuf>,
) -> Option<ResolvedJava> {
    let required = search.required_major;
    let mut warning = None;

    if let Some(path) = &search.explicit {
        if path.is_file() {
            let major = detect_java_major(path);
            let warning = (major > 0 && !is_compatible(major, required)).then(|| {
                format!(
                    "The Java chosen in Settings is Java {major}, but this version needs Java \
                     {required}. Using it anyway; clear the setting if the game doesn't start."
                )
            });
            return Some(ResolvedJava {
                javaw: path.clone(),
                major,
                warning,
            });
        }
        warning = Some(missing_choice(path));
    }

    let found = |javaw: PathBuf, major: i32| {
        Some(ResolvedJava {
            javaw,
            major,
            warning: warning.clone(),
        })
    };

    for root in &search.runtimes_roots {
        if let Some(javaw) = RuntimeDownloadService::cached_javaw_under(root, required) {
            return found(javaw, required as i32);
        }
    }

    if let Some(javaw) = search
        .bundled_root
        .as_deref()
        .and_then(|root| bundled_javaw(root, required))
    {
        return found(javaw, required as i32);
    }

    let system: Vec<(i32, PathBuf)> = system()
        .into_iter()
        .filter(|p| p.is_file())
        .map(|p| (detect_java_major(&p), p))
        .collect();
    let (major, javaw) = system
        .iter()
        .find(|(major, _)| u32::try_from(*major) == Ok(required))
        .or_else(|| {
            system
                .iter()
                .find(|(major, _)| is_compatible(*major, required))
        })?;
    found(javaw.clone(), *major)
}

/// Like [`resolve_java`], but downloads the runtime when none is installed.
pub async fn ensure_java(
    search: &JavaSearch,
    mut on_progress: impl FnMut(&str) + Send,
) -> Result<ResolvedJava> {
    if let Some(found) = resolve_java(search) {
        return Ok(found);
    }
    let major = search.required_major;
    // Nothing else fit, but the player still has to hear their setting is broken.
    let warning = search
        .explicit
        .as_ref()
        .filter(|path| !path.is_file())
        .map(|path| missing_choice(path));
    let root = search
        .runtimes_roots
        .first()
        .ok_or_else(|| unavailable(major, "no folder to download it into"))?;

    on_progress(&format!(
        "Java {major} isn't installed yet. Downloading it now (only needed once)."
    ));
    let javaw = RuntimeDownloadService::new(root.clone())
        .download(major, |stage: &str, _: f64| on_progress(stage))
        .await
        .map_err(|e| unavailable(major, &e.to_string()))?;

    Ok(ResolvedJava {
        javaw,
        major: major as i32,
        warning,
    })
}

fn missing_choice(path: &Path) -> String {
    format!(
        "The Java chosen in Settings no longer exists ({}). Using another one.",
        path.display()
    )
}

fn unavailable(major: u32, cause: &str) -> JavaError {
    JavaError::Other(format!(
        "{JAVA_UNAVAILABLE_PREFIX} {major}, which isn't installed and couldn't be downloaded. \
         Check your internet connection and press Play again, or choose a Java {major} \
         javaw.exe in Settings. Details: {cause}"
    ))
}

/// A component of the official launcher's `runtime` folder of exactly `major`.
fn bundled_javaw(root: &Path, major: u32) -> Option<PathBuf> {
    let entries = std::fs::read_dir(root).ok()?;
    entries.flatten().find_map(|entry| {
        let javaw = find_first_named(&entry.path(), "javaw.exe")?;
        let mut actual = detect_java_major(&javaw);
        if actual <= 0 {
            actual = component_major(&entry.file_name().to_string_lossy());
        }
        (u32::try_from(actual) == Ok(major)).then_some(javaw)
    })
}

/// Mojang's component names, for components without a readable version.
fn component_major(name: &str) -> i32 {
    let name = name.to_lowercase();
    [
        ("legacy", 8),
        ("alpha", 16),
        ("beta", 17),
        ("gamma", 17),
        ("delta", 21),
        ("epsilon", 25),
    ]
    .into_iter()
    .find(|(part, _)| name.contains(part))
    .map_or(0, |(_, major)| major)
}

/// Every `javaw.exe` named by `JAVA_HOME`, `PATH` and the registry. All of
/// them are returned because the first one is often the wrong version.
fn system_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(home) = std::env::var_os("JAVA_HOME") {
        out.push(PathBuf::from(home).join("bin").join("javaw.exe"));
    }
    if let Some(path) = std::env::var_os("PATH") {
        out.extend(
            std::env::split_paths(&path)
                .filter(|dir| !dir.as_os_str().is_empty())
                .map(|dir| dir.join("javaw.exe")),
        );
    }
    out.extend(registry_candidates());
    out
}

/// `JavaHome` values of installed JDKs/JREs, under `HKLM` then `HKCU`.
#[cfg(windows)]
fn registry_candidates() -> Vec<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    const SUBKEYS: [&str; 5] = [
        r"SOFTWARE\Eclipse Adoptium\JDK",
        r"SOFTWARE\Eclipse Adoptium\JRE",
        r"SOFTWARE\Microsoft\JDK",
        r"SOFTWARE\JavaSoft\Java Runtime Environment",
        r"SOFTWARE\JavaSoft\JRE",
    ];

    let mut out = Vec::new();
    for root_hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        let root = RegKey::predef(root_hive);
        for sub in SUBKEYS {
            let Ok(key) = root.open_subkey(sub) else {
                continue;
            };
            for version in key.enum_keys().flatten() {
                let Ok(version) = key.open_subkey(&version) else {
                    continue;
                };
                let home: std::io::Result<String> = version.get_value("JavaHome");
                if let Ok(home) = home {
                    if !home.is_empty() {
                        out.push(Path::new(&home).join("bin").join("javaw.exe"));
                    }
                }
            }
        }
    }
    out
}

#[cfg(not(windows))]
fn registry_candidates() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake JDK under `home` whose `release` file says `version`.
    fn jdk(home: &Path, version: &str) -> PathBuf {
        std::fs::create_dir_all(home.join("bin")).unwrap();
        std::fs::write(
            home.join("release"),
            format!("JAVA_VERSION=\"{version}\"\n"),
        )
        .unwrap();
        let javaw = home.join("bin").join("javaw.exe");
        std::fs::write(&javaw, b"x").unwrap();
        javaw
    }

    fn search(required: u32) -> JavaSearch {
        JavaSearch {
            required_major: required,
            ..Default::default()
        }
    }

    #[test]
    fn a_wrong_java_is_never_picked_so_the_right_one_gets_downloaded() {
        let tmp = tempfile::tempdir().unwrap();
        let java8 = jdk(&tmp.path().join("a"), "1.8.0_392");
        let java21 = jdk(&tmp.path().join("b"), "21.0.1");
        let unknown = tmp.path().join("c").join("javaw.exe");
        std::fs::create_dir_all(unknown.parent().unwrap()).unwrap();
        std::fs::write(&unknown, b"x").unwrap();
        jdk(&tmp.path().join("runtime").join("jre-legacy"), "1.8.0_51");

        let mut s = search(25);
        s.bundled_root = Some(tmp.path().join("runtime"));
        let system = vec![java8, java21, unknown];
        assert!(resolve_from(&s, || system).is_none());
    }

    #[test]
    fn java_8_games_need_exactly_8_and_newer_ones_prefer_exact() {
        let tmp = tempfile::tempdir().unwrap();
        let java8 = jdk(&tmp.path().join("a"), "1.8.0_392");
        let java21 = jdk(&tmp.path().join("b"), "21.0.1");
        let java17 = jdk(&tmp.path().join("c"), "17.0.9");
        let pick = |required: u32, system: Vec<PathBuf>| {
            resolve_from(&search(required), || system).map(|r| r.javaw)
        };

        assert_eq!(pick(8, vec![java21.clone(), java17.clone()]), None);
        assert_eq!(pick(8, vec![java21.clone(), java8.clone()]), Some(java8));
        assert_eq!(pick(17, vec![java21.clone(), java17.clone()]), Some(java17));
        assert_eq!(pick(17, vec![java21.clone()]), Some(java21));
    }

    #[test]
    fn a_runtime_in_the_old_location_is_still_found() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join("old");
        let javaw = jdk(&old.join("java-17").join("jdk-17"), "17.0.9");
        let mut s = search(17);
        s.runtimes_roots = vec![tmp.path().join("new"), old];
        assert_eq!(resolve_from(&s, Vec::new).unwrap().javaw, javaw);
    }

    #[test]
    fn the_chosen_java_wins_but_a_wrong_version_is_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let java8 = jdk(&tmp.path().join("a"), "1.8.0_392");
        let mut s = search(21);
        s.explicit = Some(java8.clone());
        let got = resolve_from(&s, Vec::new).unwrap();
        assert_eq!(got.javaw, java8);
        assert!(got.warning.unwrap().contains("Java 21"));
    }

    #[test]
    fn versions_without_a_java_entry_default_by_minecraft_version() {
        let profile = |id: &str| VersionProfile {
            jar_version_id: id.to_string(),
            ..Default::default()
        };
        assert_eq!(required_major(&profile("1.12.2")), 8);
        assert_eq!(required_major(&profile("1.20.4")), 17);
        assert_eq!(required_major(&profile("26.3")), 25);
    }
}
