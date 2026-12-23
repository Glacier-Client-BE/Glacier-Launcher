//! Horizon's per-world data packs: lists a world's `datapacks/` folder (with
//! the packs the game has turned off, read from the world's `level.dat`), adds
//! a `.zip` or a folder into it, and moves one to the `.trash` folder inside
//! it. Every path is checked to be a world directly under Horizon's game
//! folder's `saves`, and a pack name must be a single plain file name.
//!
//! No trash crate is used: "remove" moves the pack to `datapacks/.trash/`
//! (the game does not load it, since it has no `pack.mcmeta` at that level).

use std::path::{Path, PathBuf};

use gl_clients::horizon as hz;
use gl_nbt::Tag;
use serde::Serialize;
use tauri::State;

use super::launchers::horizon_game_dir;
use crate::state::AppState;

const DATAPACKS_DIR: &str = "datapacks";
const TRASH_DIR: &str = ".trash";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DataPackEntry {
    pub name: String,
    pub path: String,
    pub is_folder: bool,
    pub is_disabled: bool,
    pub size_bytes: u64,
    pub modified_at: String,
}

/// True when `world` is exactly one level below `saves`.
fn is_direct_child(saves: &Path, world: &Path) -> bool {
    world.parent() == Some(saves)
}

/// Resolves a world path sent by the UI, refusing anything that is not a
/// folder directly inside the game folder's `saves`. Links are resolved first,
/// so a junction pointing elsewhere is refused too.
pub(crate) fn validate_world(game: &Path, world: &str) -> Result<PathBuf, String> {
    const NOT_A_WORLD: &str = "That is not a world in Horizon's saves folder.";
    if world.trim().is_empty() {
        return Err(NOT_A_WORLD.into());
    }
    let saves = std::fs::canonicalize(game.join("saves")).map_err(|_| NOT_A_WORLD.to_string())?;
    let path = std::fs::canonicalize(world).map_err(|_| "That world was not found.".to_string())?;
    if !path.is_dir() || !is_direct_child(&saves, &path) {
        return Err(NOT_A_WORLD.into());
    }
    Ok(path)
}

/// Checks a data pack's file or folder name: one plain name, no path parts,
/// no characters Windows refuses, no leading dot (hidden and `.trash` names).
pub(crate) fn check_pack_name(name: &str) -> Result<(), String> {
    let bad = || format!("Not a valid data pack name: {name}");
    if name.is_empty() || name.len() > 200 || name == "." || name == ".." {
        return Err(bad());
    }
    if name.starts_with('.') || name.ends_with('.') || name.starts_with(' ') || name.ends_with(' ')
    {
        return Err(bad());
    }
    if name.chars().any(|c| {
        c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
    }) {
        return Err(bad());
    }
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    let reserved_port = (stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem.len() == 4
        && stem
            .chars()
            .last()
            .is_some_and(|c| ('1'..='9').contains(&c));
    if reserved_port || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return Err(bad());
    }
    Ok(())
}

fn has_zip_ext(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

fn exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// The names the game has turned off, from `Data.DataPacks.Disabled` in the
/// world's `level.dat` (gzipped NBT). Unreadable data means none are off.
fn disabled_packs(world: &Path) -> Vec<String> {
    let Ok(raw) = std::fs::read(world.join("level.dat")) else {
        return Vec::new();
    };
    let Ok(bytes) = gl_nbt::gzip_decompress(&raw) else {
        return Vec::new();
    };
    let Ok((_, root)) = gl_nbt::read_root_tag(&bytes) else {
        return Vec::new();
    };
    let disabled = root
        .find("Data")
        .and_then(|d| d.find("DataPacks"))
        .and_then(|d| d.find("Disabled"));
    match disabled {
        Some(Tag::List { items, .. }) => items
            .iter()
            .filter_map(|t| match t {
                Tag::String(s) => Some(s.clone()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Total size of a file, or of every file under a folder (links skipped).
fn size_of(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        meta.len()
    } else if meta.is_dir() {
        std::fs::read_dir(path)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| size_of(&e.path()))
            .sum()
    } else {
        0
    }
}

/// The data packs in a world's `datapacks/` folder: `.zip` files and folders,
/// newest first. The folder is not created by listing.
pub(crate) fn list_datapacks(world: &Path) -> Result<Vec<DataPackEntry>, String> {
    let dir = world.join(DATAPACKS_DIR);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let disabled = disabled_packs(world);
    let read = std::fs::read_dir(&dir).map_err(|e| e.to_string())?;
    let mut packs = Vec::new();
    for entry in read.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let is_folder = path.is_dir();
        let is_zip = path.is_file() && has_zip_ext(&name);
        if !is_folder && !is_zip {
            continue;
        }
        packs.push(DataPackEntry {
            is_disabled: disabled.contains(&format!("file/{name}")),
            size_bytes: size_of(&path),
            modified_at: gl_java::worlds::modified_at(&path),
            path: path.to_string_lossy().into_owned(),
            is_folder,
            name,
        });
    }
    packs.sort_by(|a, b| {
        b.modified_at
            .cmp(&a.modified_at)
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(packs)
}

fn check_zip_has_pack(source: &Path) -> Result<(), String> {
    let file = std::fs::File::open(source).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|_| "That file is not a readable .zip data pack.".to_string())?;
    if archive.by_name("pack.mcmeta").is_err() {
        return Err("That .zip has no pack.mcmeta at its top, so it is not a data pack.".into());
    }
    Ok(())
}

/// Copies a folder tree. A link inside it is an error, since skipping it
/// would silently leave files out of the pack.
fn copy_dir(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir(dst).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        let to = dst.join(entry.file_name());
        if ft.is_dir() {
            copy_dir(&entry.path(), &to)?;
        } else if ft.is_file() {
            std::fs::copy(entry.path(), &to).map_err(|e| e.to_string())?;
        } else {
            return Err("The data pack folder contains a link, which cannot be copied.".into());
        }
    }
    Ok(())
}

/// Copies a `.zip` or a folder with `pack.mcmeta` into the world's `datapacks/`.
/// It is copied under a hidden name first and renamed, so the game never sees
/// half a pack. An existing pack of the same name is not replaced.
/// Returns the name it was added under.
pub(crate) fn add_datapack(world: &Path, source: &Path) -> Result<String, String> {
    let meta =
        std::fs::metadata(source).map_err(|_| "That data pack was not found.".to_string())?;
    let name = source
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "That data pack has no readable name.".to_string())?
        .to_string();
    check_pack_name(&name)?;
    if meta.is_file() {
        if !has_zip_ext(&name) {
            return Err("A data pack file must be a .zip.".into());
        }
        check_zip_has_pack(source)?;
    } else if meta.is_dir() {
        if !source.join("pack.mcmeta").is_file() {
            return Err("That folder has no pack.mcmeta, so it is not a data pack.".into());
        }
    } else {
        return Err("Only a .zip or a folder can be added.".into());
    }

    let dir = world.join(DATAPACKS_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(&name);
    if exists(&dest) {
        return Err(format!(
            "A data pack named {name} is already in this world."
        ));
    }
    let part = dir.join(format!(".{name}.part"));
    if exists(&part) {
        let _ = std::fs::remove_dir_all(&part).or_else(|_| std::fs::remove_file(&part));
    }
    let copied = if meta.is_file() {
        std::fs::copy(source, &part)
            .map(|_| ())
            .map_err(|e| e.to_string())
    } else {
        copy_dir(source, &part)
    };
    if let Err(e) = copied {
        let _ = std::fs::remove_dir_all(&part).or_else(|_| std::fs::remove_file(&part));
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&part, &dest) {
        let _ = std::fs::remove_dir_all(&part).or_else(|_| std::fs::remove_file(&part));
        return Err(e.to_string());
    }
    Ok(name)
}

/// A path under `dir` for `name`, with " (2)", " (3)"… before the extension
/// when that name is taken.
fn unique_in(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !exists(&first) {
        return first;
    }
    let p = Path::new(name);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or(name);
    let ext = p.extension().and_then(|s| s.to_str());
    let mut n: u32 = 2;
    loop {
        let cand = match ext {
            Some(e) => format!("{stem} ({n}).{e}"),
            None => format!("{stem} ({n})"),
        };
        let path = dir.join(cand);
        if !exists(&path) {
            return path;
        }
        n += 1;
    }
}

/// Moves a data pack in a world's `datapacks/` to its `.trash` folder.
/// Returns where it went.
pub(crate) fn remove_datapack(world: &Path, name: &str) -> Result<PathBuf, String> {
    check_pack_name(name)?;
    let dir = world.join(DATAPACKS_DIR);
    if !exists(&dir.join(name)) {
        return Err("That data pack was not found in this world.".into());
    }
    let trash = dir.join(TRASH_DIR);
    std::fs::create_dir_all(&trash).map_err(|e| e.to_string())?;
    let target = unique_in(&trash, name);
    std::fs::rename(dir.join(name), &target).map_err(|e| e.to_string())?;
    Ok(target)
}

fn refuse_while_running(state: &AppState) -> Result<(), String> {
    if state.java_processes.pid_of(hz::PROCESS_KEY).is_some() {
        return Err("Close Horizon before changing its data packs.".into());
    }
    Ok(())
}

/// The data packs of one of Horizon's worlds (`world` is its folder path).
#[tauri::command]
pub async fn horizon_datapacks_list(
    state: State<'_, AppState>,
    world: String,
) -> Result<Vec<DataPackEntry>, String> {
    let game = horizon_game_dir(&state);
    let world = validate_world(&game, &world)?;
    list_datapacks(&world)
}

/// Adds a `.zip` or a folder to a world's data packs. Returns the name added.
#[tauri::command]
pub async fn horizon_datapack_add(
    state: State<'_, AppState>,
    world: String,
    source: String,
) -> Result<String, String> {
    refuse_while_running(&state)?;
    let game = horizon_game_dir(&state);
    let world = validate_world(&game, &world)?;
    add_datapack(&world, Path::new(&source))
}

/// Moves a data pack of a world to its `.trash` folder. Returns where it went.
#[tauri::command]
pub async fn horizon_datapack_remove(
    state: State<'_, AppState>,
    world: String,
    name: String,
) -> Result<String, String> {
    refuse_while_running(&state)?;
    let game = horizon_game_dir(&state);
    let world = validate_world(&game, &world)?;
    remove_datapack(&world, &name).map(|p| p.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gl_nbt::{gzip_compress, write_root_tag};

    /// A fresh scratch folder under the system temp dir, unique per test.
    fn scratch(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "horizon-datapacks-{tag}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn direct_child_only() {
        let saves = Path::new("g").join("saves");
        assert!(is_direct_child(&saves, &saves.join("World")));
        assert!(!is_direct_child(&saves, &saves));
        assert!(!is_direct_child(
            &saves,
            &saves.join("World").join("datapacks")
        ));
        assert!(!is_direct_child(
            &saves,
            Path::new("g").join("other").join("World").as_path()
        ));
    }

    #[test]
    fn validate_world_refuses_outside_saves() {
        let root = scratch("validate");
        let game = root.join("game");
        let world = game.join("saves").join("World");
        let outside = game.join("other").join("World");
        std::fs::create_dir_all(&world).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let game_s = game.to_string_lossy().into_owned();

        let ok = validate_world(&game, &world.to_string_lossy()).unwrap();
        assert_eq!(ok, std::fs::canonicalize(&world).unwrap());
        assert!(validate_world(&game, &outside.to_string_lossy()).is_err());
        assert!(validate_world(&game, &game.join("saves").to_string_lossy()).is_err());
        assert!(validate_world(&game, &format!("{game_s}/saves/World/..")).is_err());
        assert!(validate_world(&game, "").is_err());
        assert!(
            validate_world(&game, &game.join("saves").join("Missing").to_string_lossy()).is_err()
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn pack_names() {
        for good in ["Pack.zip", "my pack", "x", "a-b_c.zip", "Pack (2).zip"] {
            assert!(check_pack_name(good).is_ok(), "{good} should pass");
        }
        for bad in [
            "",
            ".",
            "..",
            ".hidden",
            ".trash",
            "a/b",
            "a\\b",
            "..\\x",
            "a:b",
            "bad?",
            "star*",
            "trail.",
            " lead",
            "trail ",
            "CON.zip",
            "nul",
            "COM1.zip",
            "lpt9",
            "tab\tname",
        ] {
            assert!(check_pack_name(bad).is_err(), "{bad:?} should fail");
        }
    }

    #[test]
    fn disabled_packs_read_from_level_dat() {
        let world = scratch("level");
        let strings = |v: &[&str]| Tag::List {
            element_type: gl_nbt::TagType::String,
            items: v.iter().map(|s| Tag::String((*s).into())).collect(),
        };
        let root = Tag::Compound(vec![(
            "Data".into(),
            Tag::Compound(vec![(
                "DataPacks".into(),
                Tag::Compound(vec![
                    (
                        "Disabled".into(),
                        strings(&["file/off.zip", "file/OffFolder"]),
                    ),
                    ("Enabled".into(), strings(&["vanilla"])),
                ]),
            )]),
        )]);
        let bytes = gzip_compress(&write_root_tag("", &root).unwrap()).unwrap();
        std::fs::write(world.join("level.dat"), bytes).unwrap();
        let dp = world.join("datapacks");
        std::fs::create_dir_all(dp.join("OffFolder")).unwrap();
        std::fs::write(dp.join("off.zip"), b"x").unwrap();
        std::fs::write(dp.join("on.zip"), b"x").unwrap();
        std::fs::write(dp.join("notes.txt"), b"x").unwrap();
        std::fs::write(dp.join(".x.zip.part"), b"x").unwrap();
        std::fs::create_dir_all(dp.join(TRASH_DIR)).unwrap();

        let packs = list_datapacks(&world).unwrap();
        let mut names: Vec<(String, bool)> = packs
            .iter()
            .map(|p| (p.name.clone(), p.is_disabled))
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec![
                ("OffFolder".to_string(), true),
                ("off.zip".to_string(), true),
                ("on.zip".to_string(), false),
            ]
        );
        assert!(list_datapacks(&scratch("nodp")).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&world);
    }

    #[test]
    fn add_and_remove_roundtrip() {
        let root = scratch("addremove");
        let world = root.join("World");
        std::fs::create_dir_all(&world).unwrap();

        let folder = root.join("MyPack");
        std::fs::create_dir_all(folder.join("data")).unwrap();
        std::fs::write(folder.join("pack.mcmeta"), b"{}").unwrap();
        std::fs::write(folder.join("data").join("a.txt"), b"a").unwrap();
        assert_eq!(add_datapack(&world, &folder).unwrap(), "MyPack");
        assert!(world
            .join("datapacks")
            .join("MyPack")
            .join("data")
            .join("a.txt")
            .is_file());
        assert!(add_datapack(&world, &folder).is_err(), "no overwrite");

        let no_mcmeta = root.join("Bare");
        std::fs::create_dir_all(&no_mcmeta).unwrap();
        assert!(add_datapack(&world, &no_mcmeta).is_err());

        let not_zip = root.join("fake.zip");
        std::fs::write(&not_zip, b"not a zip").unwrap();
        assert!(add_datapack(&world, &not_zip).is_err());
        let txt = root.join("readme.txt");
        std::fs::write(&txt, b"x").unwrap();
        assert!(add_datapack(&world, &txt).is_err());

        let first = remove_datapack(&world, "MyPack").unwrap();
        assert!(first.starts_with(world.join("datapacks").join(TRASH_DIR)));
        assert!(!world.join("datapacks").join("MyPack").exists());

        std::fs::create_dir_all(folder.join("data")).unwrap();
        assert_eq!(add_datapack(&world, &folder).unwrap(), "MyPack");
        let second = remove_datapack(&world, "MyPack").unwrap();
        assert_ne!(first, second, "a second trash move gets a new name");
        assert!(remove_datapack(&world, "Missing").is_err());
        assert!(remove_datapack(&world, "../World").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
