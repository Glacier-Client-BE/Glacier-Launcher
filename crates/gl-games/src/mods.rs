//! Mods in `<data>/mods`, and `mods.json`, which says which run and in what
//! order (later ones win).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::catalog::valid_id;
use crate::write_json;
use crate::zipsafe::{self, Bundle, MODS};

const MANIFEST: &str = "mod.json";
const CONTENT: &str = "content.json";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mod {
    pub id: String,
    pub file: String,
    pub is_zip: bool,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub mod_api: Option<u32>,
    pub needs: Vec<String>,
    pub clashes_with: Vec<String>,
    pub on: bool,
    pub has_rules: bool,
    /// Brings new things of its own (`content.json`).
    pub has_content: bool,
    /// What its script is written in; none for a mod that only holds data.
    pub script: Option<&'static str>,
    /// What the script may do, as `mod.json` declares it and the game enforces it.
    pub rights: Vec<String>,
    pub size_bytes: u64,
    pub warnings: Vec<String>,
    pub error: Option<String>,
    #[serde(skip)]
    paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ordered {
    pub id: String,
    #[serde(default)]
    pub on: bool,
}

#[derive(Debug, Serialize)]
pub struct Clash {
    pub path: String,
    pub mods: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ModList {
    pub mods: Vec<Mod>,
    pub clashes: Vec<Clash>,
    pub supported: bool,
}

fn dir(data: &Path) -> PathBuf {
    data.join("mods")
}

fn list_file(data: &Path) -> PathBuf {
    data.join("mods.json")
}

/// The rights the game knows, `docs/MODDING_SPEC.md` 3.
const RIGHTS: [&str; 7] = [
    "player", "world", "sound", "rules", "store", "things", "screen",
];

/// The end of `main` decides the language, as in the game.
fn language(path: &str) -> Option<&'static str> {
    let (stem, end) = path.rsplit_once('.')?;
    if stem.is_empty() || !path.split('/').all(zipsafe::safe_part) {
        return None;
    }
    match end {
        "lua" | "luau" => Some("Lua"),
        "js" => Some("JavaScript"),
        "ts" => Some("TypeScript"),
        "wasm" => Some("WebAssembly"),
        _ => None,
    }
}

/// What the game takes from a mod.
fn used(path: &str) -> bool {
    let named = |prefix: &str, ext: &str| {
        path.strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix(ext))
            .is_some_and(|name| !name.is_empty() && !name.contains('/'))
    };
    path == "rules.json"
        || named("lang/", ".txt")
        || ["sfx", "music", "ambience"]
            .iter()
            .any(|kind| named(&format!("audio/{kind}/"), ".flac"))
}

/// Never fails: what is wrong with a mod is in its `error` or `warnings`.
fn read_mod(path: &Path) -> Mod {
    let file = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let stem = if path.is_file() {
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    } else {
        file.clone()
    };
    let mut m = Mod {
        id: stem.clone(),
        name: stem,
        is_zip: path.is_file(),
        file,
        ..Mod::default()
    };
    let bundle = match Bundle::open(path, MODS) {
        Ok(bundle) => bundle,
        Err(e) => {
            m.error = Some(e);
            return m;
        }
    };
    m.size_bytes = bundle.size;
    let manifest = bundle
        .read(MANIFEST, 1024 * 1024)
        .and_then(|b| crate::parse_object(std::str::from_utf8(&b).ok()?));
    let Some(manifest) = manifest.map(Value::Object) else {
        m.error = Some("mod.json is missing or damaged.".into());
        return m;
    };
    let Some(id) = manifest["id"].as_str().filter(|id| valid_id(id)) else {
        m.error = Some("mod.json has no usable id (a-z, 0-9 and -, 2 to 40).".into());
        return m;
    };
    m.id = id.to_string();
    let text = |key: &str| manifest[key].as_str().unwrap_or_default().to_string();
    let ids = |key: &str| crate::release::notes(&manifest[key]);
    let name = text("name");
    if !name.is_empty() {
        m.name = name;
    }
    m.version = text("version");
    m.author = text("author");
    m.description = text("description");
    m.mod_api = crate::release::number(&manifest["mod_api"]);
    m.needs = ids("needs");
    m.clashes_with = ids("clashes");
    m.has_rules = bundle.files.iter().any(|f| f == "rules.json");
    m.has_content = bundle.files.iter().any(|f| f == CONTENT);
    m.paths = bundle.files.iter().filter(|f| used(f)).cloned().collect();
    if !manifest["main"].is_null() {
        let main = manifest["main"].as_str().unwrap_or_default();
        m.script = language(main).filter(|_| bundle.files.iter().any(|f| f == main));
        if m.script.is_none() {
            m.error = Some("Its script is missing, or in a language the game does not run.".into());
            return m;
        }
        let asked = crate::release::notes(&manifest["rights"]);
        m.rights = RIGHTS
            .iter()
            .filter(|r| asked.iter().any(|a| a == *r))
            .map(|r| r.to_string())
            .collect();
    }
    if manifest["schema"].as_u64().is_some_and(|s| s > 1) {
        m.warnings
            .push("Made for a newer version of the game. Parts of it may not work.".into());
    }
    // Each mod has its own of these, so they never clash.
    let own = |f: &str| {
        f == MANIFEST
            || (m.script.is_some() && (language(f).is_some() || f.starts_with("ui/")))
            || (m.has_content && (f == CONTENT || f.ends_with(".obj") || f.ends_with(".mtl")))
    };
    let ignored = bundle.files.iter().filter(|f| !used(f) && !own(f)).count();
    if ignored > 0 {
        m.warnings
            .push(format!("The game skips {ignored} of its files."));
    }
    m
}

fn read_all(data: &Path) -> Vec<Mod> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir(data))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            (e.path().is_dir() || name.ends_with(".zip")) && !name.starts_with('.')
        })
        .map(|e| e.path())
        .collect();
    paths.sort();
    let mut seen = HashSet::new();
    paths
        .iter()
        .map(|p| {
            let mut m = read_mod(p);
            if m.error.is_none() && !seen.insert(m.id.clone()) {
                m.error = Some("Another mod has the same id.".into());
            }
            m
        })
        .collect()
}

pub fn order(data: &Path) -> Vec<Ordered> {
    let map = crate::read_object(&list_file(data)).ok().flatten();
    let mut seen = HashSet::new();
    map.as_ref()
        .and_then(|m| m.get("order")?.as_array())
        .into_iter()
        .flatten()
        .filter_map(|o| serde_json::from_value::<Ordered>(o.clone()).ok())
        .filter(|o| seen.insert(o.id.clone()))
        .collect()
}

/// In play order; mods `mods.json` doesn't name yet come last, switched off.
pub fn list(data: &Path, mod_api: Option<u32>) -> ModList {
    let order = order(data);
    let mut mods = read_all(data);
    let place = |m: &Mod| {
        let found = order.iter().position(|o| o.id == m.id);
        found.filter(|_| m.error.is_none()).unwrap_or(order.len())
    };
    mods.sort_by_key(|m| (place(m), m.name.to_lowercase()));
    for m in &mut mods {
        m.on = m.error.is_none() && order.iter().any(|o| o.id == m.id && o.on);
    }

    let mut paths: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for m in mods.iter_mut().filter(|m| m.error.is_none()) {
        if !m.on {
            continue;
        }
        for path in &m.paths {
            paths.entry(path.clone()).or_default().push(m.id.clone());
        }
    }
    let clashes = paths
        .into_iter()
        .filter(|(_, mods)| mods.len() > 1)
        .map(|(path, mods)| Clash { path, mods })
        .collect();
    ModList {
        mods,
        clashes,
        supported: mod_api.is_some(),
    }
}

/// Writes `mods.json`. Keys Glacier doesn't know are kept.
pub fn set_order(data: &Path, wanted: &[Ordered]) -> Result<(), String> {
    let path = list_file(data);
    let mut map = crate::object_to_rewrite(&path)?;
    let old = map
        .get("order")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut seen = HashSet::new();
    let mut entries = Vec::new();
    for o in wanted {
        if !valid_id(&o.id) {
            return Err("That mod list is not valid.".into());
        }
        if !seen.insert(&o.id) {
            continue;
        }
        let mut entry = old
            .iter()
            .find(|e| e["id"] == o.id.as_str())
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        entry.insert("id".into(), json!(o.id));
        entry.insert("on".into(), json!(o.on));
        entries.push(Value::Object(entry));
    }
    map.entry("schema").or_insert(json!(1));
    map.insert("order".into(), Value::Array(entries));
    write_json(&path, &map)
}

/// Adds a mod, or replaces the one with its id. A new one goes last and is
/// switched on, unless it brings a script: then its rights are shown first.
pub fn import(data: &Path, source: &Path) -> Result<Mod, String> {
    let parent = dir(data);
    let staged = zipsafe::stage(source, &parent, MANIFEST, MODS, true)?;
    let new = read_mod(&staged);
    if let Some(e) = new.error {
        zipsafe::discard(&staged);
        return Err(e);
    }
    let mut trusted = new.script.is_none();
    for old in read_all(data).iter().filter(|m| m.id == new.id) {
        trusted |= old.script.is_some() && new.rights.iter().all(|r| old.rights.contains(r));
        if let Err(e) = gl_persistence::recycle(&parent.join(&old.file)) {
            zipsafe::discard(&staged);
            return Err(e.to_string());
        }
    }
    let file = zipsafe::settle(&staged, &parent, &new.id)?;
    let mut list = order(data);
    list.retain(|o| valid_id(&o.id));
    match list.iter_mut().find(|o| o.id == new.id) {
        // An update that wants more than before has to be switched on again.
        Some(o) if o.on && !trusted => {
            o.on = false;
            set_order(data, &list)?;
        }
        Some(_) => {}
        None => {
            list.push(Ordered {
                id: new.id.clone(),
                on: trusted,
            });
            set_order(data, &list)?;
        }
    }
    let mut added = read_mod(&parent.join(file));
    added.on = list.iter().any(|o| o.id == added.id && o.on);
    Ok(added)
}

/// By file name, so that a damaged mod can go too.
pub fn remove(data: &Path, file: &str) -> Result<(), String> {
    let path = dir(data).join(file);
    if !zipsafe::safe_part(file) || file.starts_with('.') || !path.exists() {
        return Err("That mod is not there any more.".into());
    }
    let gone = read_mod(&path);
    gl_persistence::recycle(&path).map_err(|e| e.to_string())?;
    let mut list = order(data);
    let listed = list.iter().any(|o| o.id == gone.id);
    if gone.error.is_none() && listed && !read_all(data).iter().any(|m| m.id == gone.id) {
        list.retain(|o| o.id != gone.id && valid_id(&o.id));
        set_order(data, &list)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{write, zip};

    fn json(id: &str, extra: &str) -> String {
        format!(r#"{{"schema":1,"id":"{id}","name":"{id}","mod_api":1{extra}}}"#)
    }

    fn on(id: &str, on: bool) -> Ordered {
        Ordered { id: id.into(), on }
    }

    #[test]
    fn order_needs_and_clashes() {
        let t = tempfile::tempdir().unwrap();
        let data = t.path().join("data");
        let source = t.path().join("x.zip");
        zip(
            &source,
            &[
                (
                    "mod.json",
                    json("dark", r#","needs":["base"],"clashes":["more"]"#).as_bytes(),
                ),
                ("lang/en.txt", b"a=1"),
                ("run.exe", b"no"),
            ],
        );
        let added = import(&data, &source).unwrap();
        assert_eq!(
            (added.file.as_str(), added.on, added.is_zip),
            ("dark.zip", true, true)
        );
        let folder = t.path().join("wrapped/inner");
        write(&folder.join(MANIFEST), json("more", r#","mod_api":2"#));
        write(&folder.join("lang/en.txt"), "a=2");
        write(&folder.join("rules.json"), "{}");
        assert!(import(&data, &t.path().join("wrapped")).unwrap().has_rules);

        let l = list(&data, Some(1));
        assert_eq!(
            l.mods.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            ["dark", "more"]
        );
        // The window says what is missing, with the names of the mods.
        assert_eq!(l.mods[0].needs, ["base"]);
        assert_eq!(l.mods[0].clashes_with, ["more"]);
        assert_eq!(l.mods[0].warnings, ["The game skips 1 of its files."]);
        assert_eq!(l.mods[1].mod_api, Some(2));
        assert_eq!(
            (l.clashes[0].path.as_str(), &l.clashes[0].mods[..]),
            ("lang/en.txt", &["dark".to_string(), "more".into()][..])
        );

        set_order(&data, &[on("more", true), on("dark", false)]).unwrap();
        let l = list(&data, None);
        assert_eq!((l.mods[0].id.as_str(), l.supported), ("more", false));
        assert!(l.clashes.is_empty());
        assert!(set_order(&data, &[on("../x", true)]).is_err());

        // The same id again replaces it and keeps its place.
        assert!(!import(&data, &source).unwrap().on);
        assert_eq!(list(&data, None).mods.len(), 2);
        remove(&data, "more").unwrap();
        assert_eq!(order(&data), [on("dark", false)]);
        assert!(remove(&data, "more").is_err() && remove(&data, "..").is_err());
        // A damaged one goes by its file name and leaves the list alone.
        write(&dir(&data).join("dark-copy/mod.json"), "{");
        remove(&data, "dark-copy").unwrap();
        assert_eq!(order(&data), [on("dark", false)]);
    }

    #[test]
    fn a_script_waits_until_its_rights_were_seen() {
        let t = tempfile::tempdir().unwrap();
        let data = t.path().join("data");
        let make = |rights: &str, main: &str| {
            let source = t.path().join("s.zip");
            let extra = format!(r#","main":"{main}","rights":{rights}"#);
            zip(
                &source,
                &[
                    ("mod.json", json("night", &extra).as_bytes()),
                    ("main.lua", b"game.say('x')"),
                    ("other.lua", b"return 1"),
                ],
            );
            import(&data, &source)
        };
        let added = make(r#"["world","sound","files"]"#, "main.lua").unwrap();
        assert_eq!((added.on, added.script), (false, Some("Lua")));
        assert_eq!(added.rights, ["world", "sound"]);
        assert!(added.warnings.is_empty());

        // Switched on, it stays on while an update asks for nothing new.
        set_order(&data, &[on("night", true)]).unwrap();
        assert!(make(r#"["world"]"#, "main.lua").unwrap().on);
        assert!(!make(r#"["world","player"]"#, "main.lua").unwrap().on);

        for bad in ["gone.lua", "main.exe", "../main.lua", ""] {
            assert!(make("[]", bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn damaged_older_newer_and_empty_mod_files() {
        let t = tempfile::tempdir().unwrap();
        let data = t.path().join("data");
        for (name, text) in [
            ("empty", ""),
            ("damaged", "{"),
            ("bad-id", r#"{"id":"No Good"}"#),
            ("older", r#"{"id":"older"}"#),
            ("newer", r#"{"schema":3,"id":"newer","later":{}}"#),
        ] {
            write(&dir(&data).join(name).join(MANIFEST), text);
        }
        write(&dir(&data).join("junk.zip"), "junk");
        let l = list(&data, Some(1));
        let by = |id: &str| l.mods.iter().find(|m| m.id == id).unwrap();
        for bad in ["empty", "damaged", "bad-id", "junk"] {
            assert!(by(bad).error.is_some(), "{bad}");
        }
        assert!(by("older").error.is_none() && by("newer").warnings.len() == 1);
        assert!(import(&data, &dir(&data).join("damaged")).is_err());

        for text in ["", "{", "7"] {
            write(&list_file(&data), text);
            assert!(order(&data).is_empty());
        }
        set_order(&data, &[on("older", true)]).unwrap();
        assert_eq!(
            std::fs::read_to_string(data.join("mods.json.bak")).unwrap(),
            "7"
        );
        write(
            &list_file(&data),
            r#"{"schema":2,"mine":1,"order":[{"id":"older","on":true,"note":1},3]}"#,
        );
        set_order(&data, &order(&data)).unwrap();
        let text = std::fs::read_to_string(list_file(&data)).unwrap();
        assert!(text.contains("mine") && text.contains("note"));
    }
}
