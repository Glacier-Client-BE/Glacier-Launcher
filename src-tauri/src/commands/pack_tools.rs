//! Resource pack tools (Quick Actions > Pack tools): check, shrink, recolour
//! and compare a pack's textures. The work lives in `gl_modpack::pack_tools`;
//! these commands run it off the UI thread and tell the panel where results went.

use std::path::{Path, PathBuf};

use gl_modpack::pack_convert::{self as conv, ConvertReport, DEFAULT_JAVA_PACK_FORMAT};
use gl_modpack::pack_tools::{self as pt, PackReport, ShrinkResult};
use serde::Serialize;

/// The file extension (`zip` or `mcpack`) of a pack, lower-case.
fn pack_ext(p: &Path) -> String {
    p.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn pack_path(path: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(path);
    if !matches!(pack_ext(&p).as_str(), "zip" | "mcpack") {
        return Err("Pick a pack saved as a .zip (Java) or .mcpack (Bedrock).".into());
    }
    if !p.is_file() {
        return Err(format!("{} doesn't exist.", p.display()));
    }
    Ok(p)
}

/// Checks a pack and lists what would stop it loading or make it heavy.
#[tauri::command]
pub async fn pack_tools_check(path: String) -> Result<PackReport, String> {
    let p = pack_path(&path)?;
    tauri::async_runtime::spawn_blocking(move || pt::check_pack(&p).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolOutput {
    pub path: String,
    pub shrink: Option<ShrinkResult>,
    pub changed: Option<usize>,
}

/// Writes a smaller copy next to the pack as `<name> (shrunk).zip`.
#[tauri::command]
pub async fn pack_tools_shrink(path: String) -> Result<ToolOutput, String> {
    let src = pack_path(&path)?;
    tauri::async_runtime::spawn_blocking(move || {
        let dst = pt::sibling_output_ext(&src, "shrunk", &pack_ext(&src));
        let shrink = pt::shrink_pack(&src, &dst).map_err(|e| e.to_string())?;
        Ok(ToolOutput {
            path: dst.to_string_lossy().into_owned(),
            shrink: Some(shrink),
            changed: None,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Writes a copy with every texture's hue turned by `degrees`, as
/// `<name> (recolored).zip`.
#[tauri::command]
pub async fn pack_tools_recolor(path: String, degrees: f32) -> Result<ToolOutput, String> {
    let src = pack_path(&path)?;
    if !degrees.is_finite() || !(-360.0..=360.0).contains(&degrees) {
        return Err("Pick a hue turn between -360° and 360°.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let dst = pt::sibling_output_ext(&src, "recolored", &pack_ext(&src));
        let changed = pt::recolor_pack(&src, &dst, degrees).map_err(|e| e.to_string())?;
        Ok(ToolOutput {
            path: dst.to_string_lossy().into_owned(),
            shrink: None,
            changed: Some(changed),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The pack's textures, sorted; at most 4000 so a huge pack stays quick.
#[tauri::command]
pub async fn pack_tools_textures(path: String) -> Result<Vec<String>, String> {
    let p = pack_path(&path)?;
    tauri::async_runtime::spawn_blocking(move || {
        pt::list_textures(&p, 4000).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// One texture of the pack as a picture file, for showing it and comparing it
/// with other packs. Returns the file's path.
#[tauri::command]
pub async fn pack_tools_texture(path: String, texture: String) -> Result<String, String> {
    let p = pack_path(&path)?;
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = pt::extract_texture(&p, &texture).map_err(|e| e.to_string())?;
        let dir = std::env::temp_dir().join("glacier-pack-tools");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let file = dir.join(texture_file_name(&p, &texture));
        std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
        Ok(file.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A file name unique to the pack and texture, so two packs never clash.
fn texture_file_name(pack: &Path, texture: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    pack.hash(&mut hasher);
    texture.hash(&mut hasher);
    let size = std::fs::metadata(pack).map(|m| m.len()).unwrap_or(0);
    size.hash(&mut hasher);
    format!("{:016x}.png", hasher.finish())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertOutput {
    pub path: String,
    pub report: ConvertReport,
}

/// Converts a pack between editions: `bedrock` makes a `.mcpack` from a Java
/// pack, `java` makes a `.zip` from a Bedrock pack with `pack_format` (default
/// 97, the newest format on current packs). Written next to the source.
#[tauri::command]
pub async fn pack_tools_convert(
    path: String,
    target: String,
    pack_format: Option<u32>,
) -> Result<ConvertOutput, String> {
    let src = pack_path(&path)?;
    let format = pack_format.unwrap_or(DEFAULT_JAVA_PACK_FORMAT);
    tauri::async_runtime::spawn_blocking(move || match target.as_str() {
        "bedrock" => {
            let dst = pt::sibling_output_ext(&src, "bedrock", "mcpack");
            let report = conv::to_bedrock(&src, &dst).map_err(|e| e.to_string())?;
            Ok(ConvertOutput {
                path: dst.to_string_lossy().into_owned(),
                report,
            })
        }
        "java" => {
            let dst = pt::sibling_output_ext(&src, "java", "zip");
            let report = conv::to_java(&src, &dst, format).map_err(|e| e.to_string())?;
            Ok(ConvertOutput {
                path: dst.to_string_lossy().into_owned(),
                report,
            })
        }
        other => Err(format!("Unknown conversion: {other}")),
    })
    .await
    .map_err(|e| e.to_string())?
}
