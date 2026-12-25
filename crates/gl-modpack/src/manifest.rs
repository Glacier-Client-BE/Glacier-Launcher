//! Parses modpack archive manifests (`manifest.json` for CurseForge,
//! `modrinth.index.json` for Modrinth/`.mrpack`) into a source-agnostic
//! [`ModpackPlan`], mirroring `ModpackInstallService.ParseCurseForgeManifest`
//! / `ParseModrinthIndex`.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use crate::error::{ModpackError, Result};
use crate::models::{CurseForgeFileRef, ModLoader, ModpackFile, ModpackPlan};

/// Opens an `.mrpack` from disk and parses its `modrinth.index.json` into a
/// [`ModpackPlan`]. The plan's name falls back to the file stem.
pub fn read_mrpack_plan(path: &Path) -> Result<ModpackPlan> {
    let file = std::fs::File::open(path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let fallback = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Imported modpack".to_string());
    parse_modrinth_index(&mut archive, &fallback)
}

/// Copies an `.mrpack`'s `overrides/` and `client-overrides/` trees into `dest`
/// and returns how many files were written. Entries that would land outside
/// `dest` are skipped.
pub fn extract_mrpack_overrides(zip_path: &Path, dest: &Path) -> Result<usize> {
    let file = std::fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let mut written = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        let Ok(rel) = name
            .strip_prefix("client-overrides")
            .or_else(|_| name.strip_prefix("overrides"))
        else {
            continue;
        };
        if rel.as_os_str().is_empty() || !is_plain_relative(rel) {
            continue;
        }
        let target: PathBuf = dest.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = std::fs::File::create(&target)?;
        std::io::copy(&mut entry, &mut out)?;
        written += 1;
    }
    Ok(written)
}

/// True when `rel` is a relative path made only of ordinary components, so
/// joining it onto a directory cannot escape that directory.
///
/// Windows drops trailing dots and spaces from names, which turns `".. "` into
/// `..`, and reads `a:b` as a hidden stream of `a`, so both are refused too.
pub fn is_plain_relative(rel: &Path) -> bool {
    !rel.as_os_str().is_empty()
        // A pack made for Windows may use `\`, which elsewhere is only a letter.
        && (cfg!(windows) || !rel.to_string_lossy().contains('\\'))
        && rel.components().all(|c| match c {
            Component::Normal(name) => {
                let name = name.to_string_lossy();
                !name.contains(':') && !name.ends_with(['.', ' '])
            }
            _ => false,
        })
}

#[cfg(test)]
mod mrpack_overrides_tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn plain_relative_rejects_escapes() {
        assert!(is_plain_relative(Path::new("mods/a.jar")));
        assert!(!is_plain_relative(Path::new("../evil.jar")));
        assert!(!is_plain_relative(Path::new("/abs/evil.jar")));
        assert!(!is_plain_relative(Path::new("")));
        assert!(!is_plain_relative(Path::new(r"mods\..\..\evil.jar")));
        assert!(!is_plain_relative(Path::new(r"C:\evil.jar")));
        assert!(!is_plain_relative(Path::new("C:evil.jar")));
        assert!(!is_plain_relative(Path::new(".. /evil.jar")));
        assert!(!is_plain_relative(Path::new("mods/a.jar:hidden")));
    }

    #[test]
    fn extracts_overrides_and_skips_escapes() {
        let root = std::env::temp_dir().join(format!("gl_mrpack_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let pack = root.join("pack.mrpack");
        {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&pack).unwrap());
            let opts: zip::write::SimpleFileOptions = Default::default();
            zip.start_file("overrides/config/a.toml", opts).unwrap();
            zip.write_all(b"x = 1").unwrap();
            zip.start_file("client-overrides/options.txt", opts)
                .unwrap();
            zip.write_all(b"fov:0.5").unwrap();
            zip.start_file("overrides/../../escape.txt", opts).unwrap();
            zip.write_all(b"nope").unwrap();
            zip.start_file("modrinth.index.json", opts).unwrap();
            zip.write_all(b"{}").unwrap();
            zip.finish().unwrap();
        }
        let dest = root.join("instance");
        std::fs::create_dir_all(&dest).unwrap();
        let written = extract_mrpack_overrides(&pack, &dest).unwrap();
        assert_eq!(written, 2);
        assert!(dest.join("config").join("a.toml").is_file());
        assert!(dest.join("options.txt").is_file());
        assert!(!root.join("escape.txt").exists());
        let _ = std::fs::remove_dir_all(root);
    }
}

/// Reads `manifest.json` out of a CurseForge modpack zip (already opened via
/// the `zip` crate) and turns it into a [`ModpackPlan`]. File entries carry a
/// `curseforge_ref` that must be resolved via [`crate::curseforge::CurseForgeClient`]
/// to get an actual download URL.
pub fn parse_curseforge_manifest<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    fallback_name: &str,
) -> Result<ModpackPlan> {
    let json = read_zip_json(archive, "manifest.json")?.ok_or_else(|| {
        ModpackError::NotFound("Not a CurseForge modpack (no manifest.json).".into())
    })?;

    let mut plan = ModpackPlan {
        name: fallback_name.to_string(),
        ..Default::default()
    };

    if let Some(n) = json.get("name").and_then(Value::as_str) {
        plan.name = n.to_string();
    }

    if let Some(mc) = json.get("minecraft") {
        if let Some(v) = mc.get("version").and_then(Value::as_str) {
            plan.minecraft_version = v.to_string();
        }
        if let Some(loaders) = mc.get("modLoaders").and_then(Value::as_array) {
            if let Some(first) = loaders.first() {
                let id = first.get("id").and_then(Value::as_str).unwrap_or("");
                let (loader, version) = parse_loader_id(id);
                plan.loader = loader;
                plan.loader_version = version;
            }
        }
    }

    if let Some(files) = json.get("files").and_then(Value::as_array) {
        for f in files {
            let project_id = f.get("projectID").and_then(Value::as_i64).unwrap_or(0) as i32;
            let file_id = f.get("fileID").and_then(Value::as_i64).unwrap_or(0) as i32;
            if project_id > 0 && file_id > 0 {
                plan.files.push(ModpackFile {
                    curseforge_ref: Some(CurseForgeFileRef {
                        project_id,
                        file_id,
                    }),
                    ..Default::default()
                });
            }
        }
    }

    Ok(plan)
}

/// Reads `modrinth.index.json` out of an `.mrpack` zip and turns it into a
/// [`ModpackPlan`]. Files with `env.client == "unsupported"` are skipped, as
/// they must not be installed on the client.
pub fn parse_modrinth_index<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    fallback_name: &str,
) -> Result<ModpackPlan> {
    let json = read_zip_json(archive, "modrinth.index.json")?.ok_or_else(|| {
        ModpackError::NotFound("Not a Modrinth pack (no modrinth.index.json).".into())
    })?;

    let mut plan = ModpackPlan {
        name: fallback_name.to_string(),
        ..Default::default()
    };

    if let Some(n) = json.get("name").and_then(Value::as_str) {
        plan.name = n.to_string();
    }

    if let Some(deps) = json.get("dependencies") {
        if let Some(mc) = deps.get("minecraft").and_then(Value::as_str) {
            plan.minecraft_version = mc.to_string();
        }
        for (key, loader) in [
            ("fabric-loader", ModLoader::Fabric),
            ("quilt-loader", ModLoader::Quilt),
            ("forge", ModLoader::Forge),
            ("neoforge", ModLoader::NeoForge),
        ] {
            if let Some(lv) = deps.get(key).and_then(Value::as_str) {
                plan.loader = Some(loader);
                plan.loader_version = lv.to_string();
                break;
            }
        }
    }

    if let Some(files) = json.get("files").and_then(Value::as_array) {
        for f in files {
            let path = f.get("path").and_then(Value::as_str).unwrap_or("");
            if path.is_empty() {
                continue;
            }

            let unsupported = f
                .get("env")
                .and_then(|e| e.get("client"))
                .and_then(Value::as_str)
                .map(|c| c.eq_ignore_ascii_case("unsupported"))
                .unwrap_or(false);
            if unsupported {
                continue;
            }

            let url = f
                .get("downloads")
                .and_then(Value::as_array)
                .and_then(|d| d.first())
                .and_then(Value::as_str)
                .unwrap_or("");
            if url.is_empty() {
                continue;
            }

            // One bad path means the pack is hostile or broken, so none of it
            // is installed. Checked here, where every caller gets its plan.
            if !is_plain_relative(Path::new(path)) {
                return Err(ModpackError::UnsafePath(path.to_string()));
            }
            if !url.to_ascii_lowercase().starts_with("https://") {
                return Err(ModpackError::UnsafePath(url.to_string()));
            }

            let sha1 = f
                .get("hashes")
                .and_then(|h| h.get("sha1"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let sha512 = f
                .get("hashes")
                .and_then(|h| h.get("sha512"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let size = f.get("fileSize").and_then(Value::as_i64).unwrap_or(-1);

            plan.files.push(ModpackFile {
                url: url.to_string(),
                relative_path: path.to_string(),
                sha1,
                sha512,
                size,
                curseforge_ref: None,
            });
        }
    }

    Ok(plan)
}

/// Splits a CurseForge `modLoaders[].id` like `"forge-47.2.0"` into
/// `(Some(Forge), "47.2.0")`.
fn parse_loader_id(id: &str) -> (Option<ModLoader>, String) {
    if id.is_empty() {
        return (None, String::new());
    }
    match id.split_once('-') {
        Some((loader, version)) => (ModLoader::parse(loader), version.to_string()),
        None => (ModLoader::parse(id), String::new()),
    }
}

/// The install profile id to select after a Fabric/Quilt install, matching
/// `ModpackInstallService.LoaderProfileId`. Forge/NeoForge installers write
/// their own profile id, so those return the bare Minecraft version.
pub fn loader_profile_id(plan: &ModpackPlan) -> String {
    match plan.loader {
        Some(ModLoader::Fabric) => format!(
            "fabric-loader-{}-{}",
            plan.loader_version, plan.minecraft_version
        ),
        Some(ModLoader::Quilt) => format!(
            "quilt-loader-{}-{}",
            plan.loader_version, plan.minecraft_version
        ),
        _ => plan.minecraft_version.clone(),
    }
}

fn read_zip_json<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    entry_name: &str,
) -> Result<Option<Value>> {
    let mut entry = match archive.by_name(entry_name) {
        Ok(e) => e,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(ModpackError::from(e)),
    };
    let mut contents = String::new();
    entry.read_to_string(&mut contents)?;
    Ok(Some(serde_json::from_str(&contents)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    fn zip_with_entry(name: &str, contents: &str) -> zip::ZipArchive<Cursor<Vec<u8>>> {
        let mut buf = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(Cursor::new(&mut buf));
            let options = zip::write::SimpleFileOptions::default();
            writer.start_file(name, options).unwrap();
            writer.write_all(contents.as_bytes()).unwrap();
            writer.finish().unwrap();
        }
        zip::ZipArchive::new(Cursor::new(buf)).unwrap()
    }

    const CF_MANIFEST: &str = r#"{
        "minecraft": {
            "version": "1.19.2",
            "modLoaders": [{ "id": "forge-43.2.0", "primary": true }]
        },
        "name": "All the Mods 8",
        "version": "1.0.0",
        "files": [
            { "projectID": 238222, "fileID": 4593548, "required": true },
            { "projectID": 0, "fileID": 0 }
        ]
    }"#;

    #[test]
    fn parses_curseforge_manifest_fixture() {
        let mut archive = zip_with_entry("manifest.json", CF_MANIFEST);
        let plan = parse_curseforge_manifest(&mut archive, "fallback").unwrap();
        assert_eq!(plan.name, "All the Mods 8");
        assert_eq!(plan.minecraft_version, "1.19.2");
        assert_eq!(plan.loader, Some(ModLoader::Forge));
        assert_eq!(plan.loader_version, "43.2.0");
        assert_eq!(plan.files.len(), 1);
        assert_eq!(
            plan.files[0].curseforge_ref,
            Some(CurseForgeFileRef {
                project_id: 238222,
                file_id: 4593548
            })
        );
    }

    #[test]
    fn errors_when_manifest_missing() {
        let mut archive = zip_with_entry("other.json", "{}");
        let err = parse_curseforge_manifest(&mut archive, "fallback").unwrap_err();
        assert!(matches!(err, ModpackError::NotFound(_)));
    }

    const MR_INDEX: &str = r#"{
        "formatVersion": 1,
        "game": "minecraft",
        "name": "Fabulously Optimized",
        "dependencies": { "minecraft": "1.20.1", "fabric-loader": "0.15.0" },
        "files": [
            {
                "path": "mods/sodium.jar",
                "hashes": { "sha1": "aaa", "sha512": "bbb" },
                "downloads": ["https://cdn.modrinth.com/sodium.jar"],
                "fileSize": 12345
            },
            {
                "path": "mods/server-only.jar",
                "env": { "client": "unsupported", "server": "required" },
                "hashes": {},
                "downloads": ["https://cdn.modrinth.com/server-only.jar"],
                "fileSize": 999
            }
        ]
    }"#;

    #[test]
    fn parses_modrinth_index_fixture_and_skips_unsupported_client_files() {
        let mut archive = zip_with_entry("modrinth.index.json", MR_INDEX);
        let plan = parse_modrinth_index(&mut archive, "fallback").unwrap();
        assert_eq!(plan.name, "Fabulously Optimized");
        assert_eq!(plan.minecraft_version, "1.20.1");
        assert_eq!(plan.loader, Some(ModLoader::Fabric));
        assert_eq!(plan.loader_version, "0.15.0");
        assert_eq!(plan.files.len(), 1);
        assert_eq!(plan.files[0].relative_path, "mods/sodium.jar");
        assert_eq!(plan.files[0].sha512, "bbb");
        assert_eq!(plan.files[0].size, 12345);
    }

    #[test]
    fn loader_profile_id_matches_fabric_and_forge_conventions() {
        let fabric_plan = ModpackPlan {
            loader: Some(ModLoader::Fabric),
            loader_version: "0.15.0".into(),
            minecraft_version: "1.20.1".into(),
            ..Default::default()
        };
        assert_eq!(
            loader_profile_id(&fabric_plan),
            "fabric-loader-0.15.0-1.20.1"
        );

        let forge_plan = ModpackPlan {
            loader: Some(ModLoader::Forge),
            minecraft_version: "1.19.2".into(),
            ..Default::default()
        };
        assert_eq!(loader_profile_id(&forge_plan), "1.19.2");
    }

    #[test]
    fn a_pack_with_an_escaping_path_or_plain_http_is_refused() {
        for (path, url) in [
            ("../../Startup/evil.bat", "https://cdn.modrinth.com/a"),
            (r"..\\..\\evil.bat", "https://cdn.modrinth.com/a"),
            ("C:/evil.bat", "https://cdn.modrinth.com/a"),
            ("mods/a.jar", "http://cdn.modrinth.com/a"),
        ] {
            let index =
                format!(r#"{{"name":"x","files":[{{"path":"{path}","downloads":["{url}"]}}]}}"#);
            let mut zip = zip_with_entry("modrinth.index.json", &index);
            assert!(
                parse_modrinth_index(&mut zip, "x").is_err(),
                "accepted {path} {url}"
            );
        }
    }
}
