//! Multiple Bedrock install instance management. Mirrors
//! `Services/BedrockInstanceService.cs`.
//!
//! Deviations from the C# original:
//! - The C# service reads/writes the active instance id through the shared
//!   `SettingsService`. To keep this crate self-contained (and independently
//!   testable against temp dirs) the active id is persisted alongside the
//!   instance list in this crate's own `instances.json` index instead.
//! - `SwitchToAsync`'s call into `VanillaVersionService` to also switch the
//!   installed game version is out of scope here (that lives in a different
//!   crate/service); callers should perform that step themselves after
//!   `switch_to` returns; the command layer performs it, see `switch_to`'s
//!   doc comment.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::backup::{BedrockBackupService, MANAGED_FOLDERS};
use crate::error::{BedrockError, IoContext, Result};
use crate::model::BedrockInstance;
use crate::util::{copy_directory, now_iso, slug, write_atomic};

#[derive(Debug, Default, Serialize, Deserialize)]
struct IndexFile {
    #[serde(default)]
    instances: Vec<BedrockInstance>,
    #[serde(default)]
    active_id: Option<String>,
}

/// Manages a set of independent Bedrock "instances" — each a self-contained
/// snapshot of the managed com.mojang folders that can be swapped in/out of
/// the live com.mojang directory.
pub struct BedrockInstanceService {
    root_dir: PathBuf,
    instances_dir: PathBuf,
    index_path: PathBuf,
    index: IndexFile,
}

impl BedrockInstanceService {
    /// `root_dir` is the service's private storage root (e.g.
    /// `~/Glacier Launcher/bedrock-instances`). `live_root` is the live
    /// com.mojang directory to seed the default instance from, if any.
    pub fn new(root_dir: impl Into<PathBuf>, live_root: Option<&Path>) -> Result<Self> {
        let root_dir = root_dir.into();
        let instances_dir = root_dir.join("instances");
        let index_path = root_dir.join("instances.json");

        std::fs::create_dir_all(&root_dir).ctx(&root_dir)?;
        std::fs::create_dir_all(&instances_dir).ctx(&instances_dir)?;

        let index = Self::load_index(&index_path)?;

        let mut svc = Self {
            root_dir,
            instances_dir,
            index_path,
            index,
        };
        svc.ensure_default_instance(live_root)?;
        Ok(svc)
    }

    pub fn instances_dir(&self) -> &Path {
        &self.instances_dir
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    pub fn instances(&self) -> Vec<BedrockInstance> {
        self.index.instances.clone()
    }

    pub fn active_instance_id(&self) -> Option<&str> {
        self.index.active_id.as_deref()
    }

    pub fn active_instance(&self) -> Result<BedrockInstance> {
        let id = self.index.active_id.as_deref();
        let found = id.and_then(|id| self.find(id));
        found
            .or_else(|| self.index.instances.first().cloned())
            .ok_or_else(|| BedrockError::InstanceNotFound("<none>".to_string()))
    }

    pub fn create(&mut self, name: &str, version_tag: &str) -> Result<BedrockInstance> {
        let now = now_iso();
        let base_id = slug(name);
        let mut id = base_id.clone();
        let mut n = 2;
        while self.find(&id).is_some() {
            id = format!("{base_id}-{n}");
            n += 1;
        }

        let name = if name.trim().is_empty() {
            "New Instance".to_string()
        } else {
            name.trim().to_string()
        };

        let directory = self.instances_dir.join(&id);
        std::fs::create_dir_all(&directory).ctx(&directory)?;

        let instance = BedrockInstance {
            id,
            name,
            version_tag: version_tag.to_string(),
            directory: directory.to_string_lossy().into_owned(),
            created_at: now.clone(),
            updated_at: now,
            accent_color: None,
        };

        self.index.instances.push(instance.clone());
        self.save_index()?;
        Ok(instance)
    }

    pub fn set_version(&mut self, id: &str, version_tag: &str) -> Result<()> {
        let now = now_iso();
        let instance = self
            .find_mut(id)
            .ok_or_else(|| BedrockError::InstanceNotFound(id.to_string()))?;
        instance.version_tag = version_tag.to_string();
        instance.updated_at = now;
        self.save_index()
    }

    pub fn rename(&mut self, id: &str, new_name: &str) -> Result<()> {
        if new_name.trim().is_empty() {
            return Ok(());
        }
        let now = now_iso();
        let instance = self
            .find_mut(id)
            .ok_or_else(|| BedrockError::InstanceNotFound(id.to_string()))?;
        instance.name = new_name.trim().to_string();
        instance.updated_at = now;
        self.save_index()
    }

    /// Sets (or clears, when `color` is `None`/empty) the per-instance accent
    /// color shown as a dot/border on the instance card (feature 40 in
    /// PARITY.md's polish pass). Purely cosmetic — no game-data side effects.
    pub fn set_accent_color(&mut self, id: &str, color: Option<String>) -> Result<()> {
        let now = now_iso();
        let instance = self
            .find_mut(id)
            .ok_or_else(|| BedrockError::InstanceNotFound(id.to_string()))?;
        instance.accent_color = color.filter(|c| !c.trim().is_empty());
        instance.updated_at = now;
        self.save_index()
    }

    /// Deletes an instance and its on-disk directory. Refuses to delete the
    /// last remaining instance or the currently-active one, mirroring the
    /// C# guard rails (returns `Ok(false)` rather than erroring, matching
    /// the original's `bool` return).
    pub fn delete(&mut self, id: &str) -> Result<bool> {
        if self.index.instances.len() <= 1 {
            return Ok(false);
        }
        if self
            .index
            .active_id
            .as_deref()
            .map(|a| a.eq_ignore_ascii_case(id))
            == Some(true)
        {
            return Ok(false);
        }

        let Some(pos) = self
            .index
            .instances
            .iter()
            .position(|i| i.id.eq_ignore_ascii_case(id))
        else {
            return Ok(false);
        };

        let instance = self.index.instances.remove(pos);
        let dir = Path::new(&instance.directory);
        if dir.is_dir() {
            let _ = std::fs::remove_dir_all(dir);
        }
        self.save_index()?;
        Ok(true)
    }

    /// Swaps the live com.mojang managed folders with the target instance's
    /// snapshot: the current live state is archived into the currently
    /// active instance's directory, then the target instance's directory is
    /// copied into the live root.
    ///
    /// The C# `SwitchToAsync` also switches the installed Minecraft build to
    /// match `instance.version_tag` after the data swap, and returns a warning
    /// string rather than a bool. That half lives in
    /// `src-tauri/src/commands/bedrock.rs::switch_bedrock_instance`, which can
    /// reach `gl_bedrock::wu`'s package registration; keeping it out of here
    /// leaves this service free of any dependency on package registration.
    ///
    /// `game_running` must be the live answer from the caller: the live
    /// folders are never touched while the game is running, so this returns
    /// [`BedrockError::GameRunning`] before doing anything.
    ///
    /// Failure handling: each folder swap is rolled back on its own failure
    /// (see [`apply_folder_set`]); if the index write fails after the live
    /// folders were already swapped, the live folders are restored from the
    /// snapshot taken at the start, and the in-memory active id is reverted.
    pub fn switch_to(&mut self, id: &str, live_root: &Path, game_running: bool) -> Result<bool> {
        if game_running {
            return Err(BedrockError::GameRunning);
        }
        let target = self
            .find(id)
            .ok_or_else(|| BedrockError::InstanceNotFound(id.to_string()))?;

        if self
            .index
            .active_id
            .as_deref()
            .map(|a| a.eq_ignore_ascii_case(id))
            == Some(true)
        {
            return Ok(false);
        }

        let current = self.index.active_id.clone().and_then(|a| self.find(&a));
        let previous_active = self.index.active_id.clone();

        // 1. Snapshot the live state into the current instance. Live is not
        //    modified by this step if it fails.
        if let Some(current) = &current {
            apply_folder_set(live_root, Path::new(&current.directory))?;
        }
        // 2. Swap the target into live. Rolls itself back on failure.
        apply_folder_set(Path::new(&target.directory), live_root)?;

        // 3. Commit the new active id. If that write fails, undo the swap so
        //    disk and index agree again.
        self.index.active_id = Some(target.id.clone());
        if let Some(stored) = self.find_mut(&target.id) {
            stored.updated_at = now_iso();
        }
        if let Err(err) = self.save_index() {
            self.index.active_id = previous_active;
            if let Some(current) = &current {
                let _ = apply_folder_set(Path::new(&current.directory), live_root);
            }
            return Err(err);
        }
        Ok(true)
    }

    /// Archives the live com.mojang state into the active instance's
    /// directory without switching instances (mirrors `SaveActiveAsync`).
    /// Refuses while the game is running, same as [`Self::switch_to`].
    pub fn save_active(&self, live_root: &Path, game_running: bool) -> Result<()> {
        if game_running {
            return Err(BedrockError::GameRunning);
        }
        let active = self.active_instance()?;
        apply_folder_set(live_root, Path::new(&active.directory))
    }

    pub fn backup_instance(
        &self,
        instance: &BedrockInstance,
        backups: &BedrockBackupService,
    ) -> Result<PathBuf> {
        backups.create_backup_from_folder(Path::new(&instance.directory), Some(&instance.name))
    }

    pub fn restore_into_instance(
        &self,
        backup_path: &Path,
        instance: &BedrockInstance,
        backups: &BedrockBackupService,
    ) -> Result<()> {
        backups.restore_backup_into_folder(backup_path, Path::new(&instance.directory))
    }

    fn find(&self, id: &str) -> Option<BedrockInstance> {
        self.index
            .instances
            .iter()
            .find(|i| i.id.eq_ignore_ascii_case(id))
            .cloned()
    }

    fn find_mut(&mut self, id: &str) -> Option<&mut BedrockInstance> {
        self.index
            .instances
            .iter_mut()
            .find(|i| i.id.eq_ignore_ascii_case(id))
    }

    fn ensure_default_instance(&mut self, live_root: Option<&Path>) -> Result<()> {
        if self.index.instances.is_empty() {
            let instance = self.create("Default", "")?;
            if let Some(live_root) = live_root {
                let _ = apply_folder_set(live_root, Path::new(&instance.directory));
            }
            self.index.active_id = Some(instance.id);
            self.save_index()?;
        } else if self.index.active_id.is_none() {
            self.index.active_id = self.index.instances.first().map(|i| i.id.clone());
            self.save_index()?;
        }
        Ok(())
    }

    fn load_index(index_path: &Path) -> Result<IndexFile> {
        if !index_path.exists() {
            return Ok(IndexFile::default());
        }
        // A read failure must not fall back to an empty index: the caller would
        // then save that empty index over the real one.
        let json = std::fs::read_to_string(index_path).ctx(index_path)?;
        match serde_json::from_str(&json) {
            Ok(index) => Ok(index),
            Err(_) => {
                // Quarantine the corrupt file so it doesn't keep failing to
                // parse on every subsequent launch, mirroring
                // JsonStore.QuarantineCorrupt.
                let quarantined = index_path.with_extension("json.corrupt");
                let _ = std::fs::rename(index_path, quarantined);
                Ok(IndexFile::default())
            }
        }
    }

    fn save_index(&self) -> Result<()> {
        let json = serde_json::to_string_pretty(&self.index)?;
        write_atomic(&self.index_path, json.as_bytes())
    }
}

/// Suffix for a managed folder parked aside while it is being replaced.
const SWAP_ASIDE_SUFFIX: &str = "gl-swap-old";

/// Replaces each managed folder under `dest_root` with the corresponding
/// folder from `source_root`, mirroring `BedrockInstanceService.SyncFolderSet`.
///
/// Each destination folder is first renamed aside (not deleted), then the
/// source is copied in. If anything fails, every folder already moved aside
/// is restored and any partial copy removed, so `dest_root` ends up exactly
/// as it was. Only after the whole set succeeds are the parked copies deleted.
fn apply_folder_set(source_root: &Path, dest_root: &Path) -> Result<()> {
    std::fs::create_dir_all(dest_root).ctx(dest_root)?;

    // (destination folder, parked-aside location) for each folder moved aside.
    let mut parked: Vec<(PathBuf, PathBuf)> = Vec::new();

    let outcome = (|| -> Result<()> {
        for folder in MANAGED_FOLDERS {
            let src = source_root.join(folder);
            let dst = dest_root.join(folder);
            let aside = dest_root.join(format!("{folder}.{SWAP_ASIDE_SUFFIX}"));

            if dst.is_dir() {
                if aside.exists() {
                    std::fs::remove_dir_all(&aside).ctx(&aside)?;
                }
                std::fs::rename(&dst, &aside).ctx(&dst)?;
                parked.push((dst.clone(), aside));
            }
            if src.is_dir() {
                copy_directory(&src, &dst)?;
            }
        }
        Ok(())
    })();

    match outcome {
        Ok(()) => {
            for (_, aside) in &parked {
                // Leftover parked copies are harmless; a later swap clears them.
                let _ = std::fs::remove_dir_all(aside);
            }
            Ok(())
        }
        Err(err) => {
            for (dst, aside) in parked.iter().rev() {
                if dst.exists() {
                    let _ = std::fs::remove_dir_all(dst);
                }
                let _ = std::fs::rename(aside, dst);
            }
            Err(err)
        }
    }
}

#[cfg(test)]
mod swap_tests {
    use super::*;
    use std::fs;

    fn write_world(com_mojang: &Path, name: &str, data: &str) {
        let world = com_mojang.join("minecraftWorlds").join(name);
        fs::create_dir_all(&world).unwrap();
        fs::write(world.join("level.dat"), data).unwrap();
    }

    fn world_data(com_mojang: &Path, name: &str) -> Option<String> {
        fs::read_to_string(
            com_mojang
                .join("minecraftWorlds")
                .join(name)
                .join("level.dat"),
        )
        .ok()
    }

    #[test]
    fn world_added_to_instance_a_is_absent_from_instance_b() {
        let tmp = tempfile::tempdir().unwrap();
        let live = tmp.path().join("live");
        fs::create_dir_all(&live).unwrap();
        let mut svc = BedrockInstanceService::new(tmp.path().join("store"), None).unwrap();
        let a = svc.active_instance().unwrap();
        let b = svc.create("B", "").unwrap();

        // World is created while instance A is active.
        write_world(&live, "WorldA", "a");
        assert!(svc.switch_to(&b.id, &live, false).unwrap());

        assert_eq!(
            world_data(&live, "WorldA"),
            None,
            "live must not show A's world"
        );
        assert_eq!(
            world_data(Path::new(&b.directory), "WorldA"),
            None,
            "instance B must not contain A's world"
        );

        // Switching back brings A's world back, from A's own snapshot.
        assert!(svc.switch_to(&a.id, &live, false).unwrap());
        assert_eq!(world_data(&live, "WorldA").as_deref(), Some("a"));
    }

    #[test]
    fn running_game_blocks_switch_and_save_without_touching_live() {
        let tmp = tempfile::tempdir().unwrap();
        let live = tmp.path().join("live");
        fs::create_dir_all(&live).unwrap();
        let mut svc = BedrockInstanceService::new(tmp.path().join("store"), None).unwrap();
        let a = svc.active_instance().unwrap();
        let b = svc.create("B", "").unwrap();
        write_world(&live, "Live", "x");

        let err = svc.switch_to(&b.id, &live, true).unwrap_err();
        assert!(matches!(err, BedrockError::GameRunning));
        assert!(svc.save_active(&live, true).is_err());
        assert_eq!(svc.active_instance_id(), Some(a.id.as_str()));
        assert_eq!(world_data(&live, "Live").as_deref(), Some("x"));
    }

    #[test]
    fn failed_index_write_restores_live_and_active_instance() {
        let tmp = tempfile::tempdir().unwrap();
        let live = tmp.path().join("live");
        fs::create_dir_all(&live).unwrap();
        let store = tmp.path().join("store");
        let mut svc = BedrockInstanceService::new(&store, None).unwrap();
        let a = svc.active_instance().unwrap();
        let b = svc.create("B", "").unwrap();
        write_world(&live, "WorldA", "a");

        // Make the index write fail: occupy instances.json with a directory.
        let index = store.join("instances.json");
        fs::remove_file(&index).unwrap();
        fs::create_dir(&index).unwrap();

        assert!(svc.switch_to(&b.id, &live, false).is_err());
        assert_eq!(svc.active_instance_id(), Some(a.id.as_str()));
        assert_eq!(world_data(&live, "WorldA").as_deref(), Some("a"));
    }

    #[test]
    fn folder_set_swap_rolls_back_earlier_folders_when_a_later_one_fails() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source");
        let dest = tmp.path().join("dest");
        write_world(&source, "W", "source");
        fs::create_dir_all(source.join("resource_packs")).unwrap();
        fs::write(source.join("resource_packs").join("p.txt"), "src").unwrap();
        write_world(&dest, "W", "dest");
        fs::create_dir_all(dest.join("resource_packs")).unwrap();
        // Blocks the second folder's parking step, after the first folder
        // (minecraftWorlds) has already been swapped.
        fs::write(dest.join("resource_packs.gl-swap-old"), "blocker").unwrap();

        assert!(apply_folder_set(&source, &dest).is_err());
        assert_eq!(world_data(&dest, "W").as_deref(), Some("dest"));
        assert!(!dest.join("resource_packs").join("p.txt").exists());
    }
}
