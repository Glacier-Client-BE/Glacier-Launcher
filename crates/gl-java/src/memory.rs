//! Suggested memory and garbage collector settings for Java instances.
//! Nothing here changes what an instance already uses: memory is only offered,
//! and the collector is picked only for the "auto" preset.

use std::path::Path;

/// Stands in the "auto" preset's arguments until launch, when the Java version
/// is known. Harmless if it ever reaches Java.
pub const AUTO_GC_MARKER: &str = "-Dglacier.gc=auto";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Recommendation {
    pub max_mb: i32,
    pub min_mb: i32,
    pub reason: String,
}

/// Alpha, beta, and everything before 1.13 (whose first snapshot is 17w43a).
/// Unknown or empty names count as new.
fn is_before_1_13(version: &str) -> bool {
    let v = version.trim().to_ascii_lowercase();
    if ["a1.", "b1.", "c0.", "rd-", "inf-"]
        .iter()
        .any(|prefix| v.starts_with(prefix))
    {
        return true;
    }
    if let Some((year, rest)) = v.split_once('w') {
        let week = rest.get(..2).and_then(|w| w.parse::<u32>().ok());
        if let (2, Ok(year), Some(week)) = (year.len(), year.parse::<u32>(), week) {
            return (year, week) < (17, 43);
        }
    }
    let Some(rest) = v.strip_prefix("1.") else {
        return false;
    };
    let minor: String = rest.chars().take_while(char::is_ascii_digit).collect();
    minor.parse::<u32>().is_ok_and(|minor| minor < 13)
}

fn gb(mb: i32) -> String {
    let text = format!("{:.1}", f64::from(mb) / 1024.0);
    format!("{} GB", text.trim_end_matches(".0"))
}

/// The memory to suggest. `total_ram_mb` is what Windows reports, 0 if unknown.
pub fn recommend(
    total_ram_mb: u64,
    mc_version: &str,
    loader_is_modded: bool,
    mod_count: usize,
) -> Recommendation {
    let (wanted, why) = if loader_is_modded {
        let mb = match mod_count {
            0..=40 => 4096,
            41..=120 => 6144,
            _ => 8192,
        };
        let noun = if mod_count == 1 { "mod" } else { "mods" };
        (mb, format!("Modded with {mod_count} {noun}."))
    } else if is_before_1_13(mc_version) {
        (
            2048,
            "Minecraft before 1.13 needs little memory.".to_string(),
        )
    } else {
        let mb = if total_ram_mb >= 7500 { 3072 } else { 2560 };
        (mb, "Vanilla Minecraft.".to_string())
    };

    // Never more than half the PC, and 2 GB stays free for Windows.
    let limit = if total_ram_mb == 0 {
        wanted
    } else {
        let limit = (total_ram_mb / 2).min(total_ram_mb.saturating_sub(2048));
        ((limit.min(16384) as i32) / 512 * 512).max(1024)
    };
    let max_mb = wanted.min(limit);
    let reason = if max_mb < wanted {
        format!(
            "{why} {} would be better, but {} leaves enough for Windows on this PC.",
            gb(wanted),
            gb(max_mb)
        )
    } else {
        why
    };
    Recommendation {
        max_mb,
        min_mb: if max_mb <= 2048 { 512 } else { 1024 },
        reason,
    }
}

/// Collector flags for a launch. Empty when the Java version is unknown.
pub fn gc_args(java_major: i32, max_mb: i32, cpu_threads: usize) -> Vec<String> {
    let flags: &[&str] = if java_major < 8 {
        &[]
    } else if java_major >= 21 && max_mb >= 8192 && cpu_threads >= 8 {
        // Generational is the default from Java 23, where the switch for it
        // is on its way out.
        if java_major <= 22 {
            &["-XX:+UseZGC", "-XX:+ZGenerational"]
        } else {
            &["-XX:+UseZGC"]
        }
    } else {
        &["-XX:+UseG1GC", "-XX:MaxGCPauseMillis=100"]
    };
    flags.iter().map(|f| f.to_string()).collect()
}

fn chooses_collector(args: &[String]) -> bool {
    args.iter()
        .any(|a| a.starts_with("-XX:+Use") && a.ends_with("GC"))
}

/// Replaces the "auto" preset's marker in a finished argument list. A collector
/// or pause target the user chose is left as it is.
pub fn resolve_auto_gc(args: &mut Vec<String>, java_major: i32, max_mb: i32, cpu_threads: usize) {
    let before = args.len();
    args.retain(|a| a != AUTO_GC_MARKER);
    if args.len() == before || chooses_collector(args) {
        return;
    }
    let has_pause = args.iter().any(|a| a.starts_with("-XX:MaxGCPauseMillis="));
    args.extend(
        gc_args(java_major, max_mb, cpu_threads)
            .into_iter()
            .filter(|a| !(has_pause && a.starts_with("-XX:MaxGCPauseMillis="))),
    );
}

/// Enabled mods in a `mods` folder, by file name only.
pub fn count_mods(mods_dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(mods_dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("jar"))
                && e.path().is_file()
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn small_and_large_pcs() {
        let max = |ram, mods| recommend(ram, "1.21.4", true, mods).max_mb;
        // 4 GB PC, as sold and as Windows reports it.
        assert_eq!(max(4096, 10), 2048);
        assert_eq!(max(3900, 10), 1536);
        // 8 GB PC.
        assert_eq!(max(8192, 40), 4096);
        assert_eq!(max(7900, 40), 3584);
        assert_eq!(max(8192, 200), 4096);
        // 64 GB PC.
        assert_eq!(max(65536, 40), 4096);
        assert_eq!(max(65536, 41), 6144);
        assert_eq!(max(65536, 121), 8192);
        assert_eq!(max(0, 121), 8192);
        assert_eq!(recommend(65536, "1.21.4", false, 500).max_mb, 3072);
        assert_eq!(recommend(65536, "1.8.9", false, 0).max_mb, 2048);
    }

    #[test]
    fn version_names() {
        for old in ["1.12.2", "1.7.10", "b1.7.3", "a1.2.6", "17w31a", "16w44a"] {
            assert!(is_before_1_13(old), "{old}");
        }
        for new in [
            "1.13",
            "1.13-pre1",
            "1.21.4",
            "26.1",
            "17w43a",
            "24w14potato",
            "",
        ] {
            assert!(!is_before_1_13(new), "{new}");
        }
    }

    #[test]
    fn zgc_needs_new_java_a_big_heap_and_threads() {
        assert_eq!(gc_args(21, 8192, 8), ["-XX:+UseZGC", "-XX:+ZGenerational"]);
        assert_eq!(gc_args(25, 8192, 16), ["-XX:+UseZGC"]);
        for (java, mb, threads) in [(17, 8192, 16), (21, 6144, 16), (21, 8192, 4), (8, 2048, 4)] {
            assert_eq!(gc_args(java, mb, threads)[0], "-XX:+UseG1GC");
        }
        assert!(gc_args(0, 8192, 8).is_empty());
    }

    #[test]
    fn auto_never_overrides_the_users_collector() {
        let mut list = args(&["-XX:+UseShenandoahGC", AUTO_GC_MARKER]);
        resolve_auto_gc(&mut list, 21, 4096, 4);
        assert_eq!(list, ["-XX:+UseShenandoahGC"]);

        let mut list = args(&["-XX:MaxGCPauseMillis=50", AUTO_GC_MARKER]);
        resolve_auto_gc(&mut list, 21, 4096, 4);
        assert_eq!(list, ["-XX:MaxGCPauseMillis=50", "-XX:+UseG1GC"]);

        let mut list = args(&["-Xmx4096M"]);
        resolve_auto_gc(&mut list, 21, 4096, 4);
        assert_eq!(list, ["-Xmx4096M"], "other presets are untouched");
    }

    #[test]
    fn only_enabled_jars_count() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.jar", "b.JAR", "c.jar.disabled", "notes.txt"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        std::fs::create_dir(dir.path().join("folder.jar")).unwrap();
        assert_eq!(count_mods(dir.path()), 2);
        assert_eq!(count_mods(&dir.path().join("missing")), 0);
    }
}
