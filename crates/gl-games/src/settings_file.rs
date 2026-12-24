//! The game's `key=value` settings file. Glacier changes one line and leaves
//! every other line, comment and line ending as it was.

use std::collections::BTreeMap;
use std::path::Path;

use crate::catalog::{Kind, Setting};
use crate::say;

/// The key and value of a line, read the way the game reads it.
fn pair(line: &str) -> Option<(&str, &str)> {
    // The game doesn't skip a byte order mark, so a first line behind one
    // doesn't count here either.
    let line = line.trim();
    if line.starts_with('#') {
        return None;
    }
    line.split_once('=').map(|(k, v)| (k.trim(), v.trim()))
}

/// The value in the catalogue's spelling, or `None` when it isn't allowed.
fn accept(setting: &Setting, value: &str) -> Option<String> {
    match setting.kind {
        Kind::Choice => setting
            .options
            .iter()
            .find(|o| o.value == value)
            .map(|o| o.value.clone()),
        Kind::Toggle => match value.to_ascii_lowercase().as_str() {
            "1" | "on" | "true" | "yes" => Some("1".into()),
            "0" | "off" | "false" | "no" => Some("0".into()),
            _ => None,
        },
        Kind::Range => value
            .parse::<i64>()
            .ok()
            .filter(|n| (setting.min..=setting.max).contains(n))
            .filter(|n| (n - setting.min) % setting.step.max(1) == 0)
            .map(|n| n.to_string()),
    }
}

/// Whether the file is there, and every setting with its default filled in. As
/// in the game, the last valid line of a key counts.
pub fn values(path: &Path, settings: &[Setting]) -> (bool, BTreeMap<String, String>) {
    let bytes = std::fs::read(path).ok();
    let text = String::from_utf8_lossy(bytes.as_deref().unwrap_or_default()).into_owned();
    let mut out: BTreeMap<String, String> = settings
        .iter()
        .map(|s| (s.key.clone(), s.default.clone()))
        .collect();
    for (key, value) in text.lines().filter_map(pair) {
        if let Some(value) = settings
            .iter()
            .find(|s| s.key == key)
            .and_then(|s| accept(s, value))
        {
            out.insert(key.to_string(), value);
        }
    }
    (bytes.is_some(), out)
}

pub fn set(path: &Path, settings: &[Setting], key: &str, value: &str) -> Result<(), String> {
    let setting = settings
        .iter()
        .find(|s| s.key == key)
        .ok_or("Glacier can't change that setting.")?;
    let value = accept(setting, value)
        .ok_or_else(|| format!("That is not a value {} can have.", setting.label))?;
    let text = match std::fs::read(path) {
        Ok(bytes) => String::from_utf8(bytes).map_err(|_| {
            "The settings file holds text Glacier can't read, so it was not changed."
        })?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(say("read the settings", e)),
    };
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    let last = lines
        .iter()
        .rposition(|l| pair(l).is_some_and(|(k, _)| k == key));
    match last {
        Some(i) => {
            let line = &lines[i];
            let end = &line[line.trim_end_matches(['\r', '\n']).len()..];
            lines[i] = format!("{key}={value}{end}");
        }
        None => {
            if lines.last().is_some_and(|l| !l.ends_with('\n')) {
                lines.push(newline.into());
            }
            lines.push(format!("{key}={value}{newline}"));
        }
    }
    gl_persistence::write_atomic(path, &lines.concat()).map_err(|e| say("save the settings", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_lines_comments_and_crlf_stay() {
        let spec = &crate::catalog::builtin()[0].settings;
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("settings.txt");
        let (exists, v) = values(&file, spec);
        assert_eq!((exists, v["volume"].as_str()), (false, "7"));

        let before = "\u{feff}# mine\r\nvolume=3\r\nrender_scale=75\r\n\r\njunk\r\nvolume = 4\r\nlang=xx\r\nguide=off";
        std::fs::write(&file, before).unwrap();
        let (exists, v) = values(&file, spec);
        assert!(exists);
        assert_eq!(
            (
                v["volume"].as_str(),
                v["guide"].as_str(),
                v["lang"].as_str()
            ),
            ("4", "0", "en")
        );

        set(&file, spec, "volume", "9").unwrap();
        set(&file, spec, "difficulty", "hard").unwrap();
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "\u{feff}# mine\r\nvolume=3\r\nrender_scale=75\r\n\r\njunk\r\nvolume=9\r\nlang=xx\r\nguide=off\r\ndifficulty=hard\r\n"
        );
    }

    #[test]
    fn bad_values_are_refused_and_nothing_changes() {
        let spec = &crate::catalog::builtin()[0].settings;
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("settings.txt");
        for (key, value) in [
            ("volume", "11"),
            ("volume", "a"),
            ("lang", "it"),
            ("guide", "maybe"),
            ("target_fps", "45"),
            ("render_scale", "50"),
            ("lang", "de\nvolume=0"),
        ] {
            assert!(set(&file, spec, key, value).is_err(), "{key}={value}");
        }
        assert!(!file.exists());
        std::fs::write(&file, [0xff, 0xfe]).unwrap();
        assert!(set(&file, spec, "volume", "1").is_err());
        assert_eq!(std::fs::read(&file).unwrap(), [0xff, 0xfe]);
        std::fs::write(&file, "").unwrap();
        set(&file, spec, "invert_look", "1").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "invert_look=1\n");
    }
}
