//! Modrinth API client (`api.modrinth.com/v2`), mirroring the C#
//! `ModrinthService`.

use serde_json::Value;

use crate::error::{ModpackError, Result};
use crate::models::{
    MrDependency, MrGalleryImage, MrProject, MrProjectDetails, MrSearchResult, MrVersion,
    MrVersionSummary,
};

/// Server-side search filters. Empty strings / vectors mean "no filter".
#[derive(Debug, Clone, Default)]
pub struct SearchFilters {
    /// Loader names such as "fabric"; a project matching any of them passes.
    pub loaders: Vec<String>,
    /// Minecraft version such as "1.21.1".
    pub game_version: String,
    /// Modrinth category such as "adventure".
    pub category: String,
    /// "relevance" | "downloads" | "newest" | "updated" | "follows".
    pub sort: String,
}

impl SearchFilters {
    /// Modrinth's `index` parameter. Unknown values fall back to relevance.
    fn index(&self) -> &'static str {
        match self.sort.as_str() {
            "downloads" => "downloads",
            "newest" => "newest",
            "updated" => "updated",
            "follows" => "follows",
            _ => "relevance",
        }
    }
}

/// Builds Modrinth's facet array: each inner list is OR-ed, the lists are AND-ed.
fn facets_json(facet_type: &str, f: &SearchFilters) -> String {
    let mut groups: Vec<Vec<String>> = Vec::new();
    if !facet_type.trim().is_empty() {
        groups.push(vec![format!("project_type:{}", facet_type.trim())]);
    }
    let loaders: Vec<String> = f
        .loaders
        .iter()
        .map(|l| l.trim().to_lowercase())
        .filter(|l| !l.is_empty())
        .map(|l| format!("categories:{l}"))
        .collect();
    if !loaders.is_empty() {
        groups.push(loaders);
    }
    if !f.game_version.trim().is_empty() {
        groups.push(vec![format!("versions:{}", f.game_version.trim())]);
    }
    if !f.category.trim().is_empty() {
        groups.push(vec![format!(
            "categories:{}",
            f.category.trim().to_lowercase()
        )]);
    }
    serde_json::to_string(&groups).unwrap_or_else(|_| "[]".to_string())
}

fn parse_gallery_image(item: &Value) -> Option<MrGalleryImage> {
    let url = item.get("url").and_then(Value::as_str)?.to_string();
    let text = |key: &str| {
        item.get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(html_decode)
    };
    Some(MrGalleryImage {
        url,
        title: text("title"),
        description: text("description"),
    })
}

fn parse_version_summary(item: &Value) -> MrVersionSummary {
    let strings = |key: &str| -> Vec<String> {
        item.get(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    let text = |key: &str| {
        item.get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    MrVersionSummary {
        name: html_decode(&text("name")),
        version_number: text("version_number"),
        game_versions: strings("game_versions"),
        loaders: strings("loaders"),
        date_published: text("date_published"),
        downloads: item.get("downloads").and_then(Value::as_i64).unwrap_or(0),
    }
}

const BASE_URL: &str = "https://api.modrinth.com/v2";
const USER_AGENT: &str = "GlacierLauncher/1.0 (glacier-launcher)";

pub struct ModrinthClient {
    http: reqwest::Client,
}

impl ModrinthClient {
    pub fn new(http: reqwest::Client) -> Self {
        Self { http }
    }

    async fn get_json(&self, url: &str) -> Result<Value> {
        let resp = self
            .http
            .get(url)
            .header("User-Agent", USER_AGENT)
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(ModpackError::Status {
                status: resp.status().as_u16(),
                message: resp.text().await.unwrap_or_default(),
            });
        }
        Ok(resp.json::<Value>().await?)
    }

    async fn post_json(&self, url: &str, body: &Value) -> Result<Value> {
        let resp = self
            .http
            .post(url)
            .header("User-Agent", USER_AGENT)
            .json(body)
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(ModpackError::Status {
                status: resp.status().as_u16(),
                message: resp.text().await.unwrap_or_default(),
            });
        }
        Ok(resp.json::<Value>().await?)
    }

    /// Searches Modrinth projects, optionally filtered to a single
    /// `project_type` facet (e.g. "mod", "modpack", "resourcepack", "shader").
    pub async fn search(
        &self,
        query: &str,
        facet_type: &str,
        limit: u32,
        offset: u32,
    ) -> Result<MrSearchResult> {
        let mut url = format!("{BASE_URL}/search?limit={limit}&offset={offset}");
        if !query.trim().is_empty() {
            url.push_str(&format!("&query={}", urlencoding_encode(query)));
        }
        if !facet_type.is_empty() {
            url.push_str(&format!("&facets=[[\"project_type:{facet_type}\"]]"));
        }

        let json = self.get_json(&url).await?;
        let projects = json
            .get("hits")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().map(parse_project).collect())
            .unwrap_or_default();
        let total_count = json.get("total_hits").and_then(Value::as_i64).unwrap_or(0) as i32;

        Ok(MrSearchResult {
            projects,
            total_count,
        })
    }

    /// Searches with server-side facets. Loaders are OR-ed together; the
    /// loader, game-version and category filters are AND-ed with each other
    /// and with the project type, which is how Modrinth's facet grammar works.
    pub async fn search_filtered(
        &self,
        query: &str,
        facet_type: &str,
        filters: &SearchFilters,
        limit: u32,
        offset: u32,
    ) -> Result<MrSearchResult> {
        let facets = facets_json(facet_type, filters);
        let mut url = format!(
            "{BASE_URL}/search?limit={limit}&offset={offset}&index={}&facets={}",
            filters.index(),
            urlencoding_encode(&facets),
        );
        if !query.trim().is_empty() {
            url.push_str(&format!("&query={}", urlencoding_encode(query)));
        }

        let json = self.get_json(&url).await?;
        let projects = json
            .get("hits")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().map(parse_project).collect())
            .unwrap_or_default();
        let total_count = json.get("total_hits").and_then(Value::as_i64).unwrap_or(0) as i32;
        Ok(MrSearchResult {
            projects,
            total_count,
        })
    }

    /// Gallery images and the full version list for one project.
    pub async fn project_details(&self, project_id: &str) -> Result<MrProjectDetails> {
        let project = self
            .get_json(&format!("{BASE_URL}/project/{project_id}"))
            .await?;
        let gallery = project
            .get("gallery")
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(parse_gallery_image).collect())
            .unwrap_or_default();
        let versions_json = self
            .get_json(&format!(
                "{BASE_URL}/project/{project_id}/version?limit=100"
            ))
            .await?;
        let versions = versions_json
            .as_array()
            .map(|vs| vs.iter().map(parse_version_summary).collect())
            .unwrap_or_default();
        Ok(MrProjectDetails { gallery, versions })
    }

    /// Fetches the newest version of a project (used both for "latest mod
    /// version" and "modpack file to install").
    pub async fn get_latest_version(&self, project_id: &str) -> Result<Option<MrVersion>> {
        let url = format!("{BASE_URL}/project/{project_id}/version?limit=1");
        let json = self.get_json(&url).await?;
        let Some(versions) = json.as_array() else {
            return Ok(None);
        };
        for ver in versions {
            if let Some(v) = parse_version(ver) {
                return Ok(Some(v));
            }
        }
        Ok(None)
    }

    /// Every version of a project, newest first (Modrinth's own order). Capped
    /// at 100 by the API page size; versions without a downloadable file are skipped.
    pub async fn list_versions(&self, project_id: &str) -> Result<Vec<MrVersion>> {
        let url = format!("{BASE_URL}/project/{project_id}/version?limit=100");
        let json = self.get_json(&url).await?;
        Ok(json
            .as_array()
            .map(|versions| versions.iter().filter_map(parse_version).collect())
            .unwrap_or_default())
    }

    /// Looks up one specific version by its id (`None` when Modrinth has no
    /// such version or it has no downloadable file).
    pub async fn get_version(&self, version_id: &str) -> Result<Option<MrVersion>> {
        let url = format!("{BASE_URL}/version/{version_id}");
        match self.get_json(&url).await {
            Ok(json) => Ok(parse_version(&json)),
            Err(ModpackError::Status { status: 404, .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Fetches the newest version of a project built for one game version and
    /// loader, so a mod is never installed into an instance it can't load in.
    pub async fn get_latest_version_for(
        &self,
        project_id: &str,
        game_version: &str,
        loader: &str,
    ) -> Result<Option<MrVersion>> {
        let url = format!(
            "{BASE_URL}/project/{project_id}/version?game_versions={}&loaders={}",
            urlencoding_encode(&format!("[\"{game_version}\"]")),
            urlencoding_encode(&format!("[\"{loader}\"]")),
        );
        let json = self.get_json(&url).await?;
        Ok(json
            .as_array()
            .and_then(|versions| versions.iter().find_map(parse_version)))
    }

    /// Every version of a project that `target` can load, newest first.
    pub async fn versions_for(
        &self,
        project_id: &str,
        target: &crate::ModTarget,
    ) -> Result<Vec<MrVersion>> {
        let loaders = serde_json::to_string(&target.loaders())?;
        let games = serde_json::to_string(&[&target.game])?;
        let url = format!(
            "{BASE_URL}/project/{project_id}/version?game_versions={}&loaders={}",
            urlencoding_encode(&games),
            urlencoding_encode(&loaders),
        );
        let json = self.get_json(&url).await?;
        Ok(json
            .as_array()
            .map(|versions| versions.iter().filter_map(parse_version).collect())
            .unwrap_or_default())
    }

    /// Fetches a project's display title (feature 12: naming dependency
    /// warnings by a human-readable title rather than a bare project id).
    pub async fn get_project_title(&self, project_id: &str) -> Result<Option<String>> {
        let url = format!("{BASE_URL}/project/{project_id}");
        let json = self.get_json(&url).await?;
        Ok(json.get("title").and_then(Value::as_str).map(html_decode))
    }

    /// One project by id or slug. Modrinth doesn't name the author here.
    pub async fn get_project(&self, project_id: &str) -> Result<MrProject> {
        let json = self
            .get_json(&format!("{BASE_URL}/project/{project_id}"))
            .await?;
        let text = |key: &str| json.get(key).and_then(Value::as_str).unwrap_or_default();
        Ok(MrProject {
            id: text("id").to_string(),
            slug: text("slug").to_string(),
            title: html_decode(text("title")),
            description: html_decode(text("description")),
            icon_url: text("icon_url").to_string(),
            author: String::new(),
            downloads: json.get("downloads").and_then(Value::as_i64).unwrap_or(0),
            project_type: text("project_type").to_string(),
            category_name: None,
        })
    }

    /// Looks up the exact version matching a jar's sha1 hash (feature 11:
    /// used to identify which installed jar corresponds to which Modrinth
    /// version before checking for an update).
    pub async fn get_version_by_hash(&self, sha1_hex: &str) -> Result<Option<MrVersion>> {
        let url = format!("{BASE_URL}/version_file/{sha1_hex}?algorithm=sha1");
        match self.get_json(&url).await {
            Ok(json) => Ok(parse_version(&json)),
            Err(ModpackError::Status { status: 404, .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Given an installed jar's sha1 hash, asks Modrinth for the newest
    /// version compatible with the given loaders/game versions (feature 11:
    /// mod update checker). Empty `loaders`/`game_versions` mean "no filter".
    pub async fn get_update_for_hash(
        &self,
        sha1_hex: &str,
        loaders: &[String],
        game_versions: &[String],
    ) -> Result<Option<MrVersion>> {
        let url = format!("{BASE_URL}/version_file/{sha1_hex}/update?algorithm=sha1");
        let body = serde_json::json!({
            "loaders": loaders,
            "game_versions": game_versions,
        });
        match self.post_json(&url, &body).await {
            Ok(json) => Ok(parse_version(&json)),
            Err(ModpackError::Status { status: 404, .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// A version of a resource pack, shader or datapack. `MrVersion` has no
/// SHA-512, which the download is checked against.
#[derive(Debug, Clone, Default)]
pub struct PackVersion {
    pub id: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub file_name: String,
    pub url: String,
    pub sha1: String,
    pub sha512: String,
}

fn parse_pack_version(ver: &Value) -> Option<PackVersion> {
    let v = parse_version(ver)?;
    let sha512 = ver
        .get("files")
        .and_then(Value::as_array)
        .and_then(|files| {
            files
                .iter()
                .find(|f| f.get("url").and_then(Value::as_str) == Some(v.url.as_str()))
        })
        .and_then(|f| f.get("hashes")?.get("sha512")?.as_str())
        .unwrap_or("")
        .to_string();
    Some(PackVersion {
        id: v.id,
        game_versions: v.game_versions,
        loaders: v.loaders,
        file_name: v.file_name,
        url: v.url,
        sha1: v.sha1,
        sha512,
    })
}

impl ModrinthClient {
    /// Every version of a project whatever its loader or game version, newest
    /// first.
    pub async fn pack_versions(&self, project_id: &str) -> Result<Vec<PackVersion>> {
        let url = format!(
            "{BASE_URL}/project/{}/version?include_changelog=false",
            urlencoding_encode(project_id)
        );
        let json = self.get_json(&url).await?;
        Ok(json
            .as_array()
            .map(|versions| versions.iter().filter_map(parse_pack_version).collect())
            .unwrap_or_default())
    }
}

fn parse_project(item: &Value) -> MrProject {
    let id = item
        .get("project_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let slug = item
        .get("slug")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let title = html_decode(item.get("title").and_then(Value::as_str).unwrap_or(""));
    let description = html_decode(
        item.get("description")
            .and_then(Value::as_str)
            .unwrap_or(""),
    );
    let icon_url = item
        .get("icon_url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let author = item
        .get("author")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let downloads = item.get("downloads").and_then(Value::as_i64).unwrap_or(0);
    let project_type = item
        .get("project_type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let category_name = item
        .get("categories")
        .and_then(Value::as_array)
        .and_then(|c| c.first())
        .and_then(Value::as_str)
        .map(str::to_string);

    MrProject {
        id,
        slug,
        title,
        description,
        icon_url,
        author,
        downloads,
        project_type,
        category_name,
    }
}

fn parse_version(ver: &Value) -> Option<MrVersion> {
    let files = ver.get("files").and_then(Value::as_array)?;
    if files.is_empty() {
        return None;
    }
    let primary = files
        .iter()
        .find(|f| f.get("primary").and_then(Value::as_bool).unwrap_or(false))
        .unwrap_or(&files[0]);

    let file_name = primary.get("filename").and_then(Value::as_str)?.to_string();
    let url = primary.get("url").and_then(Value::as_str)?.to_string();
    let size = primary.get("size").and_then(Value::as_i64).unwrap_or(0);
    let sha1 = primary
        .get("hashes")
        .and_then(|h| h.get("sha1"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let name = ver
        .get("name")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| file_name.clone());
    let id = ver
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let changelog = ver
        .get("changelog")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string);
    let dependencies = ver
        .get("dependencies")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|d| MrDependency {
                    project_id: d
                        .get("project_id")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    version_id: d
                        .get("version_id")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    dependency_type: d
                        .get("dependency_type")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                })
                .collect()
        })
        .unwrap_or_default();

    let string_list = |key: &str| -> Vec<String> {
        ver.get(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };

    Some(MrVersion {
        id,
        name,
        file_name,
        url,
        size,
        sha1,
        changelog,
        dependencies,
        game_versions: string_list("game_versions"),
        loaders: string_list("loaders"),
    })
}

fn urlencoding_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn html_decode(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH_FIXTURE: &str = r#"{
        "hits": [
            {
                "project_id": "AANobbMI",
                "slug": "sodium",
                "title": "Sodium",
                "description": "A modern rendering engine",
                "icon_url": "https://cdn.modrinth.com/data/AANobbMI/icon.png",
                "author": "jellysquid3",
                "downloads": 50000000,
                "project_type": "mod",
                "categories": ["optimization"]
            }
        ],
        "total_hits": 1
    }"#;

    #[test]
    fn parses_search_project_fixture() {
        let json: Value = serde_json::from_str(SEARCH_FIXTURE).unwrap();
        let hits = json.get("hits").unwrap().as_array().unwrap();
        let project = parse_project(&hits[0]);
        assert_eq!(project.id, "AANobbMI");
        assert_eq!(project.slug, "sodium");
        assert_eq!(project.title, "Sodium");
        assert_eq!(project.downloads, 50_000_000);
        assert_eq!(project.project_type, "mod");
        assert_eq!(project.category_name.as_deref(), Some("optimization"));
    }

    const VERSION_FIXTURE: &str = r#"[
        {
            "id": "abc123",
            "name": "Sodium 0.5.8",
            "files": [
                { "filename": "sodium-fabric-0.5.8.jar", "url": "https://cdn.modrinth.com/data/AANobbMI/versions/abc/sodium.jar", "size": 123456, "primary": true },
                { "filename": "sodium-fabric-0.5.8-sources.jar", "url": "https://cdn.modrinth.com/x.jar", "size": 999, "primary": false }
            ]
        }
    ]"#;

    #[test]
    fn parses_latest_version_and_prefers_primary_file() {
        let json: Value = serde_json::from_str(VERSION_FIXTURE).unwrap();
        let arr = json.as_array().unwrap();
        let v = parse_version(&arr[0]).unwrap();
        assert_eq!(v.id, "abc123");
        assert_eq!(v.file_name, "sodium-fabric-0.5.8.jar");
        assert_eq!(v.size, 123456);
    }

    #[test]
    fn pack_version_takes_the_hashes_of_the_primary_file() {
        let json = serde_json::json!({
            "id": "v1",
            "game_versions": ["1.21.1"],
            "loaders": ["minecraft"],
            "files": [
                { "filename": "extra.zip", "url": "u1", "primary": false, "hashes": { "sha512": "no" } },
                { "filename": "pack.zip", "url": "u2", "primary": true, "hashes": { "sha1": "a", "sha512": "b" } }
            ]
        });
        let v = parse_pack_version(&json).unwrap();
        assert_eq!(
            (v.file_name.as_str(), v.sha1.as_str(), v.sha512.as_str()),
            ("pack.zip", "a", "b")
        );
    }

    #[test]
    fn returns_none_when_no_files() {
        let json = serde_json::json!({ "id": "x", "files": [] });
        assert!(parse_version(&json).is_none());
    }

    /// Run by hand: `cargo test -p gl-modpack -- --ignored real_modrinth`
    #[tokio::test]
    #[ignore = "needs the internet"]
    async fn real_modrinth_versions_and_dependencies_fit_the_instance() {
        let client = ModrinthClient::new(reqwest::Client::new());
        let target = crate::ModTarget {
            game: "1.21.11".into(),
            loader: "fabric".into(),
        };
        let api = client.versions_for("fabric-api", &target).await.unwrap();
        assert!(!api.is_empty());
        assert!(api
            .iter()
            .all(|v| target.accepts(&v.game_versions, &v.loaders)));
        // Mod Menu needs Fabric API and Text Placeholder API.
        let plan = crate::dependencies::resolve_modrinth_plan(&client, "modmenu", None, &target)
            .await
            .unwrap();
        assert!(plan.files.len() > 1, "{plan:?}");
        for file in &plan.files {
            let v = client.get_version(&file.version_id).await.unwrap().unwrap();
            assert!(target.accepts(&v.game_versions, &v.loaders), "{}", v.name);
        }
        let old = crate::ModTarget {
            game: "1.2.5".into(),
            loader: "fabric".into(),
        };
        let none = crate::dependencies::resolve_modrinth_plan(&client, "modmenu", None, &old).await;
        assert!(none.unwrap_err().to_string().contains("Minecraft 1.2.5"));
    }
}
