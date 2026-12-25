//! One set of rules for every zip and folder that comes from outside: nothing
//! may leave its folder, and the real number of bytes is limited.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use zip::ZipArchive;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub files: usize,
    pub bytes: u64,
}

const MB: u64 = 1024 * 1024;
pub const GAME: Limits = Limits {
    files: 5_000,
    bytes: 4 * 1024 * MB,
};
/// The game reads no more than this from a mod.
pub const MODS: Limits = Limits {
    files: 500,
    bytes: 128 * MB,
};
pub const PACKS: Limits = Limits {
    files: 500,
    bytes: 64 * MB,
};

/// A file inside a zip: its cleaned name (`/` separated) and its place in the
/// archive.
#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    index: usize,
}

/// The name with `/` separators, or why it can't be used.
pub fn clean_name(raw: &str) -> Result<String, String> {
    let name = raw.replace('\\', "/");
    let name = name.strip_suffix('/').unwrap_or(&name);
    if name.split('/').all(safe_part) {
        Ok(name.to_string())
    } else {
        Err(format!("It holds an unsafe file name: {raw:?}"))
    }
}

/// One folder or file name that Windows keeps exactly as written.
pub fn safe_part(part: &str) -> bool {
    let stem = part
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let numbered = stem.len() == 4
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem.ends_with(|c: char| c.is_ascii_digit());
    !part.is_empty()
        && !part.ends_with(['.', ' '])
        && !part.contains(|c: char| c.is_control() || "<>:\"/\\|?*".contains(c))
        && !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !numbered
}

/// Refuses names that differ only by case, and a file that is also a folder.
#[derive(Default)]
struct Names {
    /// Lowercased path to "is a folder".
    seen: HashMap<String, bool>,
}

impl Names {
    fn add(&mut self, name: &str, folder: bool) -> Result<(), String> {
        let lower = name.to_lowercase();
        let parents = lower.match_indices('/').map(|(i, _)| (&lower[..i], true));
        for (path, is_folder) in parents.chain([(lower.as_str(), folder)]) {
            match self.seen.insert(path.to_string(), is_folder) {
                None => {}
                Some(true) if is_folder => {}
                Some(_) => return Err(format!("It holds {name:?} twice.")),
            }
        }
        Ok(())
    }
}

fn open(zip: &Path) -> Result<ZipArchive<File>, String> {
    let file = File::open(zip).map_err(|e| crate::say("open the file", e))?;
    ZipArchive::new(file).map_err(|_| "This is not a zip file, or it is damaged.".to_string())
}

fn too_big(limits: Limits) -> String {
    format!(
        "It is too big: at most {} files and {} MB.",
        limits.files,
        limits.bytes / MB
    )
}

/// The files of a zip, after every rule that can be checked without unpacking.
pub fn entries(zip: &Path, limits: Limits) -> Result<Vec<Entry>, String> {
    let mut archive = open(zip)?;
    if archive.len() > limits.files * 2 {
        return Err(too_big(limits));
    }
    let mut names = Names::default();
    let mut out = Vec::new();
    let mut declared = 0u64;
    for index in 0..archive.len() {
        let entry = archive
            .by_index_raw(index)
            .map_err(|_| "The zip file is damaged.".to_string())?;
        if entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            return Err("It holds a link, which is not allowed.".into());
        }
        let raw = entry
            .name()
            .map_err(|_| "It holds a file name that can't be read.".to_string())?
            .into_owned();
        let folder = raw.ends_with(['/', '\\']);
        let name = clean_name(&raw)?;
        names.add(&name, folder)?;
        if folder {
            continue;
        }
        declared = declared.saturating_add(entry.size());
        if out.len() == limits.files || declared > limits.bytes {
            return Err(too_big(limits));
        }
        out.push(Entry { name, index });
    }
    Ok(out)
}

/// The single folder everything is in, with its `/`, or "".
pub fn wrapper(entries: &[Entry], marker: &str) -> String {
    if entries.iter().any(|e| e.name == marker) {
        return String::new();
    }
    entries
        .first()
        .and_then(|e| e.name.split_once('/'))
        .map(|(top, _)| format!("{top}/"))
        .filter(|top| entries.iter().all(|e| e.name.starts_with(top)))
        .unwrap_or_default()
}

/// The text of one file, `None` when it isn't there or is over `max` bytes.
pub fn read(zip: &Path, entry: &Entry, max: u64) -> Option<Vec<u8>> {
    let mut archive = open(zip).ok()?;
    let file = archive.by_index(entry.index).ok()?;
    let mut out = Vec::new();
    file.take(max + 1).read_to_end(&mut out).ok()?;
    (out.len() as u64 <= max).then_some(out)
}

/// Unpacks into `dest`, which must not exist yet. Nothing stays on failure.
pub fn unpack(zip: &Path, dest: &Path, limits: Limits) -> Result<(), String> {
    let list = entries(zip, limits)?;
    let result = unpack_into(zip, &list, dest, limits);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(dest);
    }
    result
}

fn unpack_into(zip: &Path, list: &[Entry], dest: &Path, limits: Limits) -> Result<(), String> {
    let mut archive = open(zip)?;
    std::fs::create_dir_all(dest).map_err(|e| crate::say("unpack", e))?;
    let mut left = limits.bytes;
    for entry in list {
        let file = archive
            .by_index(entry.index)
            .map_err(|_| "The zip file is damaged.".to_string())?;
        let path = dest.join(&entry.name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| crate::say("unpack", e))?;
        }
        let mut out = File::create_new(&path).map_err(|e| crate::say("unpack", e))?;
        // The sizes in the header can lie, so the bytes are counted here.
        let written =
            io::copy(&mut file.take(left + 1), &mut out).map_err(|e| crate::say("unpack", e))?;
        left = left.checked_sub(written).ok_or_else(|| too_big(limits))?;
    }
    Ok(())
}

/// Every file below `dir` with its size, names `/` separated. Links are refused.
pub fn walk(dir: &Path) -> Result<Vec<(String, u64)>, String> {
    let mut out = Vec::new();
    let mut stack = vec![String::new()];
    while let Some(prefix) = stack.pop() {
        let entries =
            std::fs::read_dir(dir.join(&prefix)).map_err(|e| crate::say("read the folder", e))?;
        for entry in entries {
            let entry = entry.map_err(|e| crate::say("read the folder", e))?;
            let meta = entry
                .metadata()
                .map_err(|e| crate::say("read the folder", e))?;
            if gl_persistence::is_link(&meta) {
                return Err("It holds a link, which is not allowed.".into());
            }
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if meta.is_dir() {
                stack.push(format!("{name}/"));
            } else {
                out.push((name, meta.len()));
            }
            // A folder that is far too big is not walked to its end.
            if out.len() + stack.len() > 4 * GAME.files {
                return Err("The folder holds too many files.".into());
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Copies a folder into `dest`, which must not exist yet, under the zip rules.
pub fn copy_folder(src: &Path, dest: &Path, limits: Limits) -> Result<(), String> {
    let files = walk(src)?;
    if files.len() > limits.files || files.iter().map(|f| f.1).sum::<u64>() > limits.bytes {
        return Err(too_big(limits));
    }
    let copy = || -> Result<(), String> {
        std::fs::create_dir_all(dest).map_err(|e| crate::say("copy", e))?;
        for (name, _) in &files {
            clean_name(name)?;
            let to = dest.join(name);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent).map_err(|e| crate::say("copy", e))?;
            }
            std::fs::copy(src.join(name), to).map_err(|e| crate::say("copy", e))?;
        }
        Ok(())
    };
    let result = copy();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(dest);
    }
    result
}

/// Zips a folder's files to `dest`, replacing it only when complete.
/// `skip` is a folder at the top that stays out.
pub fn zip_folder(src: &Path, dest: &Path, skip: &str) -> Result<(), String> {
    let mut files = walk(src)?;
    files.retain(|(name, _)| name.split('/').next() != Some(skip));
    let mut tmp = dest.as_os_str().to_owned();
    tmp.push(".part");
    let tmp = Path::new(&tmp);
    let write = || -> Result<(), String> {
        let fail = |e: &dyn std::fmt::Display| crate::say("write the file", e);
        let mut zip = zip::ZipWriter::new(File::create(tmp).map_err(|e| fail(&e))?);
        for (name, _) in &files {
            zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
                .map_err(|e| fail(&e))?;
            let mut file = File::open(src.join(name)).map_err(|e| fail(&e))?;
            io::copy(&mut file, &mut zip).map_err(|e| fail(&e))?;
        }
        zip.finish().map_err(|e| fail(&e))?;
        std::fs::rename(tmp, dest).map_err(|e| fail(&e))
    };
    let result = write();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}

/// Reads every byte of a zip that is kept as it is, under the limit.
fn read_through(zip: &Path, limits: Limits) -> Result<(), String> {
    let mut archive = open(zip)?;
    let mut left = limits.bytes;
    for entry in entries(zip, limits)? {
        let file = archive
            .by_index(entry.index)
            .map_err(|_| "The zip file is damaged.".to_string())?;
        let read = io::copy(&mut file.take(left + 1), &mut io::sink())
            .map_err(|_| "The zip file is damaged.".to_string())?;
        left = left.checked_sub(read).ok_or_else(|| too_big(limits))?;
    }
    Ok(())
}

/// A pack or mod on disk: a folder, or a zip read in place.
pub struct Bundle {
    path: PathBuf,
    entries: Option<Vec<Entry>>,
    /// Every file, `/` separated.
    pub files: Vec<String>,
    pub size: u64,
}

impl Bundle {
    pub fn open(path: &Path, limits: Limits) -> Result<Self, String> {
        let (entries, files, size) = if path.is_dir() {
            let walked = walk(path)?;
            let size = walked.iter().map(|f| f.1).sum();
            let files: Vec<String> = walked.into_iter().map(|f| f.0).collect();
            if files.len() > limits.files || size > limits.bytes {
                return Err(too_big(limits));
            }
            (None, files, size)
        } else {
            let list = entries(path, limits)?;
            let files = list.iter().map(|e| e.name.clone()).collect();
            let size = path.metadata().map_or(0, |m| m.len());
            (Some(list), files, size)
        };
        Ok(Self {
            path: path.to_path_buf(),
            entries,
            files,
            size,
        })
    }

    pub fn is_zip(&self) -> bool {
        self.entries.is_some()
    }

    /// `None` when the file isn't there or is over `max` bytes.
    pub fn read(&self, name: &str, max: u64) -> Option<Vec<u8>> {
        match &self.entries {
            Some(list) => read(&self.path, list.iter().find(|e| e.name == name)?, max),
            None => {
                let file = File::open(self.path.join(self.files.iter().find(|f| *f == name)?));
                let mut out = Vec::new();
                file.ok()?.take(max + 1).read_to_end(&mut out).ok()?;
                (out.len() as u64 <= max).then_some(out)
            }
        }
    }
}

/// Brings a pack or mod into `parent` under a hidden name. With `keep_zip` a
/// zip with `marker` at its top stays a zip; anything else becomes a folder.
/// The caller renames or removes what is returned.
pub fn stage(
    source: &Path,
    parent: &Path,
    marker: &str,
    limits: Limits,
    keep_zip: bool,
) -> Result<PathBuf, String> {
    let missing = || format!("There is no {marker} in it.");
    std::fs::create_dir_all(parent).map_err(|e| crate::say("make the folder", e))?;
    let staged = crate::staging(parent);
    if source.is_dir() {
        let inner: Vec<PathBuf> = std::fs::read_dir(source)
            .map_err(|e| crate::say("read the folder", e))?
            .flatten()
            .map(|e| e.path())
            .collect();
        let root = if source.join(marker).is_file() {
            source
        } else {
            match inner.as_slice() {
                [only] if only.join(marker).is_file() => only,
                _ => return Err(missing()),
            }
        };
        copy_folder(root, &staged, limits)?;
        return Ok(staged);
    }
    let list = entries(source, limits)?;
    let top = wrapper(&list, marker);
    if !list.iter().any(|e| e.name == format!("{top}{marker}")) {
        return Err(missing());
    }
    if top.is_empty() && keep_zip {
        read_through(source, limits)?;
        let staged = staged.with_extension("zip");
        std::fs::copy(source, &staged).map_err(|e| crate::say("copy", e))?;
        return Ok(staged);
    }
    if top.is_empty() {
        unpack(source, &staged, limits)?;
        return Ok(staged);
    }
    let unpacked = crate::staging(parent);
    unpack(source, &unpacked, limits)?;
    let moved = std::fs::rename(unpacked.join(top.trim_end_matches('/')), &staged);
    let _ = std::fs::remove_dir_all(&unpacked);
    moved.map_err(|e| crate::say("unpack", e))?;
    Ok(staged)
}

/// A file or folder name made from what the player or the file called it.
pub fn clean_stem(wanted: &str) -> String {
    let kept: String = wanted
        .chars()
        .filter(|c| !c.is_control() && !"<>:\"/\\|?*".contains(*c))
        .take(60)
        .collect();
    let kept = kept.trim_matches(['.', ' ']);
    if safe_part(kept) {
        kept.to_string()
    } else {
        "import".to_string()
    }
}

/// Renames what was staged to `stem` (and `.zip`), numbered if that is taken.
pub fn settle(staged: &Path, parent: &Path, stem: &str) -> Result<String, String> {
    let ext = if staged.is_file() { ".zip" } else { "" };
    let mut name = format!("{stem}{ext}");
    let mut n = 1;
    while parent.join(&name).exists() {
        n += 1;
        name = format!("{stem} {n}{ext}");
    }
    std::fs::rename(staged, parent.join(&name)).map_err(|e| crate::say("add it", e))?;
    Ok(name)
}

pub fn discard(staged: &Path) {
    let _ = std::fs::remove_dir_all(staged);
    let _ = std::fs::remove_file(staged);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::zip;

    #[test]
    fn unsafe_names_are_refused() {
        for bad in [
            "../x",
            "a/../x",
            "/x",
            r"\x",
            "C:/x",
            "C:x",
            "a//b",
            "./a",
            "CON",
            "a/nul.txt",
            "com1.png",
            "Lpt9",
            "a.",
            "a ",
            "a/b:stream",
            "a?b",
            "x\u{1}",
        ] {
            assert!(clean_name(bad).is_err(), "{bad:?}");
        }
        for good in [
            "a/b.png",
            r"a\b.png",
            "console.txt",
            "com10",
            ".hidden",
            "dir/",
        ] {
            assert!(clean_name(good).is_ok(), "{good:?}");
        }
    }

    #[test]
    fn a_bad_zip_is_refused_and_leaves_nothing() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("a.zip");
        let dest = t.path().join("out");
        let cases: [&[(&str, &[u8])]; 4] = [
            &[("../evil", b"x")],
            &[("A.txt", b"x"), ("a.txt", b"y")],
            &[("a", b"x"), ("a/b", b"y")],
            &[("ok", b"x"), ("/abs", b"y")],
        ];
        for files in cases {
            zip(&path, files);
            assert!(unpack(&path, &dest, PACKS).is_err(), "{files:?}");
            assert!(!dest.exists() && !t.path().join("evil").exists());
        }
        std::fs::write(&path, "not a zip").unwrap();
        assert!(unpack(&path, &dest, PACKS).is_err());
    }

    #[test]
    fn links_and_limits_are_refused() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("a.zip");
        let mut w = zip::ZipWriter::new(File::create(&path).unwrap());
        w.add_symlink("l", "target", zip::write::SimpleFileOptions::default())
            .unwrap();
        w.finish().unwrap();
        assert!(entries(&path, PACKS).unwrap_err().contains("link"));

        zip(&path, &[("a", b"123"), ("b", b"456")]);
        let dest = t.path().join("out");
        for limits in [
            Limits {
                files: 1,
                bytes: 100,
            },
            Limits { files: 9, bytes: 5 },
        ] {
            assert!(unpack(&path, &dest, limits).is_err());
            assert!(!dest.exists());
        }
        unpack(&path, &dest, Limits { files: 2, bytes: 6 }).unwrap();
        assert!(copy_folder(&dest, &t.path().join("c"), Limits { files: 1, bytes: 9 }).is_err());
    }

    #[test]
    fn the_real_size_counts_not_the_one_in_the_header() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("a.zip");
        zip(&path, &[("a", &[7; 4000])]);
        let mut bytes = std::fs::read(&path).unwrap();
        // The size fields of the local and the central header, made to lie.
        for (mark, offset) in [(b"PK\x03\x04", 22), (b"PK\x01\x02", 24)] {
            let at = bytes.windows(4).position(|w| w == mark).unwrap() + offset;
            bytes[at..at + 4].copy_from_slice(&1u32.to_le_bytes());
        }
        std::fs::write(&path, bytes).unwrap();
        let limits = Limits {
            files: 9,
            bytes: 100,
        };
        assert!(entries(&path, limits).is_ok());
        let dest = t.path().join("out");
        assert!(unpack(&path, &dest, limits).is_err());
        assert!(!dest.exists());
    }

    #[test]
    fn a_zip_round_trips_and_its_wrapper_is_found() {
        let t = tempfile::tempdir().unwrap();
        crate::testing::write(&t.path().join("src/top/manifest.json"), "{}");
        let out = t.path().join("a.zip");
        zip_folder(&t.path().join("src"), &out, "").unwrap();
        let list = entries(&out, PACKS).unwrap();
        assert_eq!(wrapper(&list, "manifest.json"), "top/");
        assert_eq!(read(&out, &list[0], 100).unwrap(), b"{}");
        assert_eq!(read(&out, &list[0], 1), None);
    }
}
