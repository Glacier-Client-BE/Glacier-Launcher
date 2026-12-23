//! Local Bedrock skin-pack generator. Bedrock exposes no skin API, so
//! "apply" means writing a one-skin pack into `skin_packs/` which the user
//! then selects in the game's Dressing Room.

use std::path::Path;

use crate::error::{BedrockError, IoContext, Result};
use crate::paths::live_dir_for;
use crate::util::write_atomic;

/// Fixed so re-applying overwrites the same pack instead of piling up copies.
const PACK_UUID: &str = "6f1d2a7e-3b0c-4d8a-9c55-2a7b1e4f9d10";
const MODULE_UUID: &str = "b3c8e5f2-71a4-4e69-8d0b-5e9a4c2d7f31";
const PACK_DIR: &str = "GlacierLauncherSkin";
const MAX_BYTES: u64 = 4 * 1024 * 1024;

fn invalid(msg: impl Into<String>) -> BedrockError {
    BedrockError::LaunchFailed(msg.into())
}

/// Reads the PNG IHDR and returns (width, height), or an error if not a PNG.
fn png_dimensions(bytes: &[u8]) -> Result<(u32, u32)> {
    if bytes.len() < 24
        || bytes[..8] != [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]
        || &bytes[12..16] != b"IHDR"
    {
        return Err(invalid("That file is not a valid PNG image."));
    }
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    Ok((w, h))
}

/// Validates the skin PNG and installs (or overwrites) the skin pack.
/// Returns the pack directory.
pub fn apply_skin(png_path: &Path, slim: bool) -> Result<std::path::PathBuf> {
    let meta = std::fs::metadata(png_path).ctx(png_path)?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err(invalid("The skin must be a PNG file under 4 MB."));
    }
    let bytes = std::fs::read(png_path).ctx(png_path)?;
    let (w, h) = png_dimensions(&bytes)?;
    if !matches!((w, h), (64, 64) | (64, 32) | (128, 128)) {
        return Err(invalid(format!(
            "Bedrock skins must be 64x64, 64x32 or 128x128 (this one is {w}x{h})."
        )));
    }

    let dir = live_dir_for("skin_packs").join(PACK_DIR);
    let geometry = if slim {
        "geometry.humanoid.customSlim"
    } else {
        "geometry.humanoid.custom"
    };

    let manifest = serde_json::json!({
        "format_version": 2,
        "header": {
            "name": "Glacier Launcher Skin",
            "uuid": PACK_UUID,
            "version": [1, 0, 0],
            "min_engine_version": [1, 16, 0]
        },
        "modules": [{
            "type": "skin_pack",
            "uuid": MODULE_UUID,
            "version": [1, 0, 0]
        }]
    });
    let skins = serde_json::json!({
        "serialize_name": "GlacierLauncherSkin",
        "localization_name": "GlacierLauncherSkin",
        "skins": [{
            "localization_name": "GlacierSkin",
            "geometry": geometry,
            "texture": "skin.png",
            "type": "free"
        }]
    });
    let lang = "skin.GlacierLauncherSkin.GlacierSkin=Glacier Skin\nskinpack.GlacierLauncherSkin=Glacier Launcher\n";

    // The skin.png goes first: a half-written pack never has a manifest that
    // points at a missing texture.
    write_atomic(&dir.join("skin.png"), &bytes)?;
    write_atomic(
        &dir.join("skins.json"),
        serde_json::to_string_pretty(&skins)?.as_bytes(),
    )?;
    write_atomic(&dir.join("texts").join("en_US.lang"), lang.as_bytes())?;
    write_atomic(&dir.join("texts").join("languages.json"), b"[\"en_US\"]")?;
    write_atomic(
        &dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)?.as_bytes(),
    )?;
    Ok(dir)
}
