//! What an instance can load. Every mod install and update asks here, so a file
//! made for another Minecraft version or loader never reaches a mods folder.

const LOADERS: [&str; 4] = ["fabric", "quilt", "forge", "neoforge"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModTarget {
    /// The Minecraft version, for example "1.21.11".
    pub game: String,
    /// Lowercase: "fabric", "quilt", "forge" or "neoforge".
    pub loader: String,
}

impl ModTarget {
    /// The loaders whose mods run here. Quilt also runs Fabric mods.
    pub fn loaders(&self) -> Vec<&str> {
        match self.loader.as_str() {
            "quilt" => vec!["quilt", "fabric"],
            other => vec![other],
        }
    }

    /// `loaders` may be mixed into `game_versions`, which is how CurseForge
    /// lists them. A file that names no loader at all is judged by game version.
    pub fn accepts(&self, game_versions: &[String], loaders: &[String]) -> bool {
        let named: Vec<String> = loaders
            .iter()
            .chain(game_versions)
            .map(|l| l.to_lowercase())
            .filter(|l| LOADERS.contains(&l.as_str()))
            .collect();
        game_versions.contains(&self.game)
            && (named.is_empty() || self.loaders().iter().any(|l| named.iter().any(|n| n == l)))
    }

    /// CurseForge's number for the loader.
    pub fn curseforge_loader(&self) -> Option<i32> {
        match self.loader.as_str() {
            "forge" => Some(1),
            "fabric" => Some(4),
            "quilt" => Some(5),
            "neoforge" => Some(6),
            _ => None,
        }
    }
}

impl std::fmt::Display for ModTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let loader = match self.loader.as_str() {
            "fabric" => "Fabric",
            "quilt" => "Quilt",
            "forge" => "Forge",
            "neoforge" => "NeoForge",
            other => other,
        };
        write!(f, "Minecraft {} with {loader}", self.game)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn only_files_for_this_game_version_and_loader_fit() {
        let fabric = ModTarget {
            game: "1.21.11".into(),
            loader: "fabric".into(),
        };
        // The real case: Fabric API for 26.4 went into a 1.21.11 instance.
        assert!(!fabric.accepts(&list(&["26.4"]), &list(&["fabric"])));
        assert!(fabric.accepts(&list(&["1.21.10", "1.21.11"]), &list(&["fabric"])));
        assert!(!fabric.accepts(&list(&["1.21.11"]), &list(&["neoforge"])));
        // CurseForge's way of listing it.
        assert!(fabric.accepts(&list(&["Fabric", "1.21.11", "Client"]), &[]));
        assert!(!fabric.accepts(&list(&["Forge", "1.21.11"]), &[]));
        assert!(fabric.accepts(&list(&["1.21.11"]), &[]));

        let quilt = ModTarget {
            loader: "quilt".into(),
            ..fabric
        };
        assert!(quilt.accepts(&list(&["1.21.11"]), &list(&["fabric"])));
        assert_eq!(quilt.to_string(), "Minecraft 1.21.11 with Quilt");
    }
}
