//! The game's save files and Glacier's backups of them.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::catalog::Game;
use crate::store::Paths;
use crate::{iso, say, staging, write_bytes, write_json};

const INDEX: &str = "glacier-backup.json";
const KEEP_AUTOMATIC: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    Manual,
    BeforeRestore,
    BeforeUpdate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    #[serde(skip_deserializing)]
    pub id: String,
    pub created_at: String,
    #[serde(skip_deserializing)]
    pub size: u64,
    pub files: Vec<String>,
    pub reason: Reason,
}

#[derive(Debug, Serialize)]
pub struct SaveInfo {
    pub file: String,
    pub label: String,
    pub exists: bool,
    pub size: u64,
    pub modified: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AchievementCount {
    pub unlocked: usize,
    pub total: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saves {
    pub data_dir: String,
    pub files: Vec<SaveInfo>,
    pub achievements: AchievementCount,
    pub backups: Vec<Backup>,
}

pub fn overview(paths: &Paths, game: &Game) -> Saves {
    let files = game
        .save_files
        .iter()
        .map(|s| {
            let meta = std::fs::metadata(paths.data.join(&s.file))
                .ok()
                .filter(|m| m.is_file());
            SaveInfo {
                file: s.file.clone(),
                label: s.label.clone(),
                exists: meta.is_some(),
                size: meta.as_ref().map_or(0, |m| m.len()),
                modified: meta.and_then(|m| m.modified().ok()).map(iso),
            }
        })
        .collect();
    Saves {
        data_dir: paths.data.to_string_lossy().into_owned(),
        files,
        achievements: achievements(&paths.data, game),
        backups: list(paths),
    }
}

/// Lines like `ach.explorer=1`, counted the way the game reads them.
fn achievements(data: &Path, game: &Game) -> AchievementCount {
    let Some(spec) = &game.achievements else {
        return AchievementCount {
            unlocked: 0,
            total: 0,
        };
    };
    let text = std::fs::read(data.join(&spec.file)).unwrap_or_default();
    let unlocked: std::collections::HashSet<String> = String::from_utf8_lossy(&text)
        .trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|l| l.split_once('='))
        .filter(|(k, v)| k.trim().starts_with(&spec.prefix) && v.trim() == "1")
        .map(|(k, _)| k.trim().to_string())
        .collect();
    AchievementCount {
        unlocked: unlocked.len().min(spec.total),
        total: spec.total,
    }
}

/// Newest first. A folder without a readable index is not offered.
pub fn list(paths: &Paths) -> Vec<Backup> {
    let mut out: Vec<Backup> = std::fs::read_dir(paths.backups())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| read(&e.path(), &e.file_name().to_string_lossy()))
        .collect();
    out.sort_by(|a, b| (&b.created_at, &b.id).cmp(&(&a.created_at, &a.id)));
    out
}

fn read(dir: &Path, id: &str) -> Option<Backup> {
    if id.starts_with('.') {
        return None;
    }
    let map = crate::read_object(&dir.join(INDEX)).ok()??;
    let mut backup: Backup = serde_json::from_value(map.into()).ok()?;
    backup.id = id.to_string();
    backup.size = backup
        .files
        .iter()
        .filter_map(|f| dir.join(f).metadata().ok())
        .map(|m| m.len())
        .sum();
    Some(backup)
}

/// Copies the save files that exist. `None` when there are none.
pub fn backup(paths: &Paths, game: &Game, reason: Reason) -> Result<Option<String>, String> {
    let id = write_backup(paths, game, reason)?;
    prune(paths)?;
    Ok(id)
}

fn write_backup(paths: &Paths, game: &Game, reason: Reason) -> Result<Option<String>, String> {
    let files: Vec<String> = game
        .save_files
        .iter()
        .map(|s| s.file.clone())
        .filter(|f| paths.data.join(f).is_file())
        .collect();
    if files.is_empty() {
        return Ok(None);
    }
    let dir = paths.backups();
    let now = SystemTime::now();
    let stamp: String = iso(now)
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == 'T')
        .collect();
    let mut id = stamp.replace('T', "-");
    let mut n = 1;
    while dir.join(&id).exists() {
        n += 1;
        id = format!("{}-{n:03}", stamp.replace('T', "-"));
    }
    let stage = staging(&dir);
    let copy = || -> Result<(), String> {
        std::fs::create_dir_all(&stage).map_err(|e| say("back up", e))?;
        for file in &files {
            std::fs::copy(paths.data.join(file), stage.join(file))
                .map_err(|e| say(&format!("back up {file}"), e))?;
        }
        let index = Backup {
            id: String::new(),
            created_at: iso(now),
            size: 0,
            files: files.clone(),
            reason,
        };
        write_json(&stage.join(INDEX), &index)?;
        std::fs::rename(&stage, dir.join(&id)).map_err(|e| say("back up", e))
    };
    let result = copy();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&stage);
    }
    result.map(|_| Some(id))
}

/// Backups the player made stay; of the automatic ones only the newest ten.
fn prune(paths: &Paths) -> Result<(), String> {
    for old in list(paths)
        .into_iter()
        .filter(|b| b.reason != Reason::Manual)
        .skip(KEEP_AUTOMATIC)
    {
        std::fs::remove_dir_all(paths.backups().join(old.id))
            .map_err(|e| say("remove an old backup", e))?;
    }
    Ok(())
}

fn find(paths: &Paths, id: &str) -> Result<(PathBuf, Backup), String> {
    let gone = || "That backup is not there any more.".to_string();
    if !crate::zipsafe::safe_part(id) {
        return Err(gone());
    }
    let dir = paths.backups().join(id);
    let backup = read(&dir, id).ok_or_else(gone)?;
    Ok((dir, backup))
}

/// Puts a backup's files back, after backing up what is there. A file the
/// backup doesn't have is left as it is.
pub fn restore(paths: &Paths, game: &Game, id: &str) -> Result<(), String> {
    let (dir, backup) = find(paths, id)?;
    let mut contents = Vec::new();
    for save in &game.save_files {
        if backup.files.contains(&save.file) {
            let bytes = std::fs::read(dir.join(&save.file))
                .map_err(|e| say(&format!("read {} from the backup", save.file), e))?;
            contents.push((&save.file, bytes));
        }
    }
    write_backup(paths, game, Reason::BeforeRestore)?;
    for (file, bytes) in contents {
        write_bytes(&paths.data.join(file), &bytes)
            .map_err(|e| say(&format!("restore {file}"), e))?;
    }
    // Only now, so the backup being restored can't be the one pruned.
    prune(paths)
}

/// To the Recycle Bin.
pub fn delete(paths: &Paths, id: &str) -> Result<(), String> {
    let (dir, _) = find(paths, id)?;
    gl_persistence::recycle(&dir).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::setup;
    use crate::testing::write;

    #[test]
    fn backup_then_restore_round_trips_with_a_safety_backup() {
        let (_t, paths, game) = setup();
        assert_eq!(backup(&paths, game, Reason::Manual).unwrap(), None);
        write(&paths.data.join("save.txt"), "old");
        write(
            &paths.data.join("achievements.txt"),
            "ach.a=1\nach.a=1\nach.b=0\n# c\n",
        );
        let id = backup(&paths, game, Reason::Manual).unwrap().unwrap();
        write(&paths.data.join("save.txt"), "new");
        write(&paths.data.join("settings.txt"), "lang=de\n");

        restore(&paths, game, &id).unwrap();
        assert_eq!(
            std::fs::read_to_string(paths.data.join("save.txt")).unwrap(),
            "old"
        );
        assert!(paths.data.join("settings.txt").exists());
        let o = overview(&paths, game);
        assert_eq!((o.achievements.unlocked, o.achievements.total), (1, 32));
        assert_eq!(o.backups.len(), 2);
        assert_eq!(o.backups[0].reason, Reason::BeforeRestore);
        assert_eq!(o.backups[0].files.len(), 3);
        assert_eq!(o.backups[1].size, 3 + 28);
        let json = serde_json::to_value(&o).unwrap();
        assert_eq!(json["backups"][0]["reason"], "before-restore");

        restore(&paths, game, &o.backups[0].id).unwrap();
        assert_eq!(
            std::fs::read_to_string(paths.data.join("save.txt")).unwrap(),
            "new"
        );
        assert!(restore(&paths, game, "..").is_err());
        delete(&paths, &id).unwrap();
        assert!(restore(&paths, game, &id).is_err());
    }

    #[test]
    fn only_ten_automatic_backups_stay_and_damaged_ones_are_skipped() {
        let (_t, paths, game) = setup();
        write(&paths.data.join("save.txt"), "x");
        backup(&paths, game, Reason::Manual).unwrap();
        let first = backup(&paths, game, Reason::BeforeUpdate).unwrap().unwrap();
        for _ in 0..9 {
            backup(&paths, game, Reason::BeforeUpdate).unwrap();
        }
        // Restoring the oldest of them must not lose it on the way.
        restore(&paths, game, &first).unwrap();
        let all = list(&paths);
        assert_eq!(
            all.iter().filter(|b| b.reason != Reason::Manual).count(),
            10
        );
        assert_eq!(all.len(), 11);
        for bad in ["", "{", r#"{"createdAt":"x","files":[],"reason":"later"}"#] {
            write(&paths.backups().join("bad").join(INDEX), bad);
            assert_eq!(list(&paths).len(), 11);
        }
    }
}
