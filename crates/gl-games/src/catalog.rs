//! The games Glacier knows. Everything about a game comes from its entry.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::zipsafe::safe_part;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    #[serde(default = "one")]
    pub schema: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub studio: String,
    /// Shown on the game's page before it is installed.
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub accent: String,
    #[serde(default)]
    pub background: Background,
    #[serde(default)]
    pub release: ReleaseSource,
    pub windows: Program,
    #[serde(default)]
    pub linux: Option<Program>,
    #[serde(alias = "data_dir")]
    pub data_dir: String,
    #[serde(default)]
    pub supports: Vec<String>,
    #[serde(default)]
    pub teaser: String,
    #[serde(default)]
    pub settings_file: String,
    #[serde(default)]
    pub save_files: Vec<SaveFile>,
    #[serde(default)]
    pub achievements: Option<Achievements>,
    #[serde(default)]
    pub settings: Vec<Setting>,
    #[serde(default)]
    pub packs: PackSpec,
}

fn one() -> u32 {
    1
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Background {
    pub kind: String,
    #[serde(default)]
    pub moods: Vec<String>,
    #[serde(default)]
    pub default: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReleaseSource {
    #[serde(default)]
    pub index: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Program {
    pub exe: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveFile {
    pub file: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Achievements {
    pub file: String,
    pub prefix: String,
    pub total: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Choice,
    Toggle,
    Range,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Setting {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub hint: String,
    #[serde(default)]
    pub group: String,
    pub kind: Kind,
    #[serde(default)]
    pub options: Vec<Choice>,
    #[serde(default)]
    pub min: i64,
    #[serde(default)]
    pub max: i64,
    #[serde(default = "one_step")]
    pub step: i64,
    pub default: String,
}

fn one_step() -> i64 {
    1
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PackSpec {
    #[serde(default)]
    pub pieces: Vec<Piece>,
    #[serde(default)]
    pub parts: Vec<Part>,
    #[serde(default)]
    pub anchors: Vec<String>,
    #[serde(default)]
    pub colors: Vec<Color>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Piece {
    pub name: String,
    pub label: String,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub name: String,
    pub label: String,
    pub can_hide: bool,
    /// Where the game puts it: a corner, an edge or the middle, and how far from there.
    pub anchor: String,
    pub offset: [f64; 2],
    /// The box it shares with others side by side; moving one lays out all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<String>,
    /// Only for parts with a fixed width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Color {
    pub key: String,
    pub label: String,
    pub default: String,
}

/// `[a-z0-9-]{2,40}`, for games and mods alike.
pub fn valid_id(id: &str) -> bool {
    (2..=40).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The usable entries. One made for a newer launcher, or a broken one, is left
/// out; only a file that isn't a list at all is an error.
pub fn parse(text: &str) -> Result<Vec<Game>, String> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let list: Vec<serde_json::Value> =
        serde_json::from_str(text).map_err(|_| "The game catalogue is damaged.".to_string())?;
    Ok(list
        .into_iter()
        .filter_map(|v| serde_json::from_value::<Game>(v).ok())
        .filter(|g| g.schema <= 1 && valid_id(&g.id))
        .collect())
}

pub fn builtin() -> &'static [Game] {
    static GAMES: OnceLock<Vec<Game>> = OnceLock::new();
    GAMES.get_or_init(|| parse(include_str!("../assets/catalog.json")).unwrap_or_default())
}

pub fn find(id: &str) -> Result<&'static Game, String> {
    builtin()
        .iter()
        .find(|g| g.id == id)
        .ok_or_else(|| "Glacier doesn't know that game.".to_string())
}

impl Game {
    /// The program's path inside an installed version.
    pub fn exe(&self) -> &str {
        match &self.linux {
            Some(linux) if cfg!(target_os = "linux") => &linux.exe,
            _ => &self.windows.exe,
        }
    }

    pub fn supports(&self, what: &str) -> bool {
        self.supports.iter().any(|s| s == what)
    }

    /// Where the game keeps saves, settings, packs and mods.
    pub fn data_path(&self, appdata: &Path) -> Result<PathBuf, String> {
        let rest = self
            .data_dir
            .strip_prefix("%APPDATA%/")
            .filter(|rest| rest.split('/').all(safe_part))
            .ok_or("This game's data folder is not one Glacier can use.")?;
        Ok(appdata.join(rest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_catalogue_is_complete() {
        let game = find("lost-in-the-forest").unwrap();
        assert_eq!(builtin().len(), 1);
        assert_eq!(game.settings.len(), 12);
        assert_eq!(game.packs.anchors.len(), 9);
        assert!(find("other").is_err());
        let json = serde_json::to_value(game).unwrap();
        assert_eq!(json["dataDir"], "%APPDATA%/LostInTheForest");
        assert_eq!(json["packs"]["parts"][0]["canHide"], true);
        assert!(game
            .data_path(Path::new("a"))
            .unwrap()
            .ends_with("LostInTheForest"));
    }

    #[test]
    fn the_piece_sizes_match_the_originals() {
        let pieces = &builtin()[0].packs.pieces;
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../frontend/public/games/lost-in-the-forest/ui");
        assert_eq!(pieces.len(), 18);
        for piece in pieces {
            let name = &piece.name;
            let bytes = std::fs::read(dir.join(format!("{name}.png"))).unwrap();
            assert_eq!(
                crate::packs::png_size(&bytes),
                Some((piece.w, piece.h)),
                "{name}"
            );
        }
    }

    #[test]
    fn older_newer_damaged_and_empty_catalogues() {
        let old = r#"{"id":"ab","name":"A","windows":{"exe":"a.exe"},"data_dir":"%APPDATA%/A"}"#;
        let new = r#"{"schema":9,"id":"cd","name":"C","windows":{"exe":"c.exe"},"data_dir":"x"}"#;
        let extra = r#"{"id":"ef","name":"E","windows":{"exe":"e"},"dataDir":"x","later":true}"#;
        let list = parse(&format!("[{old},{new},{extra},{{\"id\":3}}]")).unwrap();
        assert_eq!(
            list.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(),
            ["ab", "ef"]
        );
        assert!(list[1].data_path(Path::new("a")).is_err());
        assert!(parse("[{").is_err());
        assert!(parse("").unwrap().is_empty());
    }
}
