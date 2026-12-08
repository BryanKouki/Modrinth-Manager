//! Modrinth Manager core, shared by the window and the command line.
//!
//! Network: api.modrinth.com and cdn.modrinth.com, plus the official loader
//! metadata services only while saving a collection as .mrpack.
//! Nothing downloaded is ever executed.

pub mod collection;
pub mod doctor;
pub mod game;
pub mod pack;
pub mod prism;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha512};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

const API: &str = "https://api.modrinth.com";
const CDN: &str = "https://cdn.modrinth.com/";
const USER_AGENT: &str = concat!("BryanKouki/ModrinthManager/", env!("CARGO_PKG_VERSION"), " (github.com/BryanKouki)");
const PLUGIN_LOADERS: [&str; 9] = ["bukkit", "spigot", "paper", "purpur", "folia", "sponge", "velocity", "waterfall", "bungeecord"];

pub const LOADER_POPULARITY: [&str; 14] = ["neoforge", "fabric", "forge", "quilt", "paper", "spigot", "purpur", "bukkit", "folia", "sponge", "velocity", "waterfall", "bungeecord", "datapack"];

#[derive(Clone, Copy, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Lang { #[default] En, Pt }

impl Lang {
    pub fn t(self, en: &'static str, pt: &'static str) -> &'static str {
        if self == Lang::Pt { pt } else { en }
    }
}

#[derive(Serialize)]
pub struct Problem { pub name: String, pub reason: String }

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub output_path: String,
    /// What the result needs to run, e.g. "Minecraft 1.21.1, fabric-loader 0.16.9".
    pub note: String,
    pub success: Vec<String>,
    pub failed: Vec<Problem>,
    pub incompatible: Vec<Problem>,
    pub skipped: Vec<String>,
    pub cancelled: bool,
}

#[derive(Serialize, Clone)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Event {
    Log { level: &'static str, message: String },
    Progress { done: usize, total: usize },
}

#[derive(Deserialize, Clone)]
pub struct Project {
    pub id: String,
    pub slug: Option<String>,
    pub title: Option<String>,
    #[serde(default)]
    pub project_type: String,
    pub client_side: Option<String>,
    pub server_side: Option<String>,
    /// Every game version any of its versions supports.
    #[serde(default)]
    pub game_versions: Vec<String>,
}

impl Project {
    pub fn name(&self) -> String {
        self.title.clone().or_else(|| self.slug.clone()).unwrap_or_else(|| self.id.clone())
    }
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Version {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version_number: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub version_type: String,
    #[serde(default)]
    pub date_published: String,
    #[serde(default)]
    pub files: Vec<VersionFile>,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
}

impl Version {
    pub fn primary(&self) -> Option<&VersionFile> {
        self.files.iter().find(|f| f.primary).or(self.files.first())
    }
}

#[derive(Deserialize, Serialize, Clone)]
pub struct VersionFile {
    pub url: String,
    pub filename: String,
    #[serde(default)]
    pub primary: bool,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub hashes: HashMap<String, String>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Dependency {
    pub project_id: Option<String>,
    #[serde(default)]
    pub dependency_type: String,
}

/// A search result.
#[derive(Deserialize, Serialize)]
pub struct Hit {
    #[serde(alias = "project_id")]
    pub id: String,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub downloads: u64,
    /// Game versions, oldest first.
    #[serde(default)]
    pub versions: Vec<String>,
    /// Includes the loaders.
    #[serde(default)]
    pub categories: Vec<String>,
}

// -- pure rules ---------------------------------------------------------------

/// A bare ID or slug, or a modrinth.com/<kind>/<id> link.
pub fn modrinth_id(input: &str, kind: &str) -> Option<String> {
    let s = input.trim();
    let s = s.split_once(&format!("modrinth.com/{kind}/")).map_or(s, |(_, rest)| rest);
    let id = s.split(['/', '?', '#']).next().unwrap_or("");
    valid_id(id).then(|| id.to_string())
}

/// IDs and slugs go into API paths: nothing but letters, digits, "-" and "_".
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Makes a name safe as a single path component on Windows, Linux and macOS.
pub fn sanitize(name: &str) -> String {
    let clean: String = name.trim().chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .collect();
    let clean = clean.trim_end_matches([' ', '.']);
    let stem = clean.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit()));
    match clean {
        "" => "modrinth".into(),
        c if reserved => format!("_{c}"),
        c => c.into(),
    }
}

pub fn folder_for(project_type: &str, loaders: &[String]) -> &'static str {
    let has = |set: &[&str]| loaders.iter().any(|l| set.contains(&l.to_lowercase().as_str()));
    match project_type {
        "shader" => "shaderpacks",
        "resourcepack" => "resourcepacks",
        _ if has(&["datapack"]) => "datapacks",
        _ if has(&PLUGIN_LOADERS) => "plugins",
        _ => "mods",
    }
}

/// The loaders whose mods a game runs: Quilt also runs Fabric mods.
pub fn loaders_for(loader: &str) -> Vec<String> {
    match loader.trim().to_lowercase().as_str() {
        "" => vec![],
        "quilt" => vec!["quilt".into(), "fabric".into()],
        other => vec![other.into()],
    }
}

/// Newest stable release, or the newest version when there is none (or stable is not preferred).
pub fn newest<'a>(versions: impl Iterator<Item = &'a Version> + Clone, prefer_stable: bool) -> Option<&'a Version> {
    let pick = |releases_only: bool| versions.clone()
        .filter(|v| !releases_only || v.version_type == "release")
        .max_by(|a, b| a.date_published.cmp(&b.date_published));
    prefer_stable.then(|| pick(true)).flatten().or_else(|| pick(false))
}

pub fn pick_version<'a>(versions: &'a [Version], mc: &str, loader: &str, project_type: &str, prefer_stable: bool) -> Option<&'a Version> {
    newest(usable(versions, mc, loader, project_type).into_iter(), prefer_stable)
}

/// The versions a download could use for this game version and loader.
pub fn usable<'a>(versions: &'a [Version], mc: &str, loader: &str, project_type: &str) -> Vec<&'a Version> {
    let same: Vec<&Version> = versions.iter().filter(|v| v.game_versions.iter().any(|g| g == mc)).collect();
    let has = |v: &Version, name: &str| v.loaders.iter().any(|l| l.eq_ignore_ascii_case(name));
    match project_type {
        "resourcepack" => same.into_iter().filter(|v| v.loaders.is_empty() || has(v, "minecraft")).collect(),
        "shader" => same,
        _ => {
            let exact: Vec<&Version> = same.iter().copied().filter(|v| has(v, loader)).collect();
            if exact.is_empty() {
                same.into_iter().filter(|v| has(v, "datapack") || PLUGIN_LOADERS.iter().any(|p| has(v, p))).collect()
            } else {
                exact
            }
        }
    }
}

/// Appends " (2)", " (3)", ... so nothing is ever overwritten.
pub fn unique_path(dir: &Path, name: &str, ext: &str) -> PathBuf {
    let mut path = dir.join(format!("{name}{ext}"));
    let mut i = 2;
    while path.exists() {
        path = dir.join(format!("{name} ({i}){ext}"));
        i += 1;
    }
    path
}

/// `unique_path` for a file name that carries its extension.
pub fn free_path(dir: &Path, filename: &str) -> PathBuf {
    match filename.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => unique_path(dir, stem, &format!(".{ext}")),
        _ => unique_path(dir, filename, ""),
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha512_file(path: &Path) -> Option<String> {
    fs::read(path).ok().map(|b| hex(&Sha512::digest(b)))
}

/// A folder inside the destination, so the final move is an instant rename. Removed on every exit path.
pub(crate) struct Staging(pub PathBuf);

impl Staging {
    pub(crate) fn new(destination: &Path) -> std::io::Result<Staging> {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let path = destination.join(format!(".mrm-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&path)?;
        Ok(Staging(path))
    }
}

impl Drop for Staging {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

// -- network ------------------------------------------------------------------

#[derive(Clone)]
pub struct Client(reqwest::Client);

impl Client {
    pub fn new() -> Client {
        Client(reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .https_only(true)
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(30))
            .build()
            .expect("TLS backend"))
    }

    /// Sends with retries on rate limit (429), server errors and network errors.
    async fn send(&self, build: impl Fn() -> reqwest::RequestBuilder) -> Option<reqwest::Response> {
        for attempt in 1..=4u64 {
            let wait = match build().send().await {
                Ok(r) if r.status().is_success() => return Some(r),
                Ok(r) if r.status().as_u16() == 429 => r.headers().get("x-ratelimit-reset")
                    .and_then(|h| h.to_str().ok()?.parse().ok())
                    .unwrap_or(attempt * 5)
                    .min(60),
                Ok(r) if r.status().is_server_error() => attempt,
                Ok(_) => return None,
                Err(_) => attempt,
            };
            if attempt < 4 {
                tokio::time::sleep(Duration::from_secs(wait)).await;
            }
        }
        None
    }

    pub(crate) async fn json<T: serde::de::DeserializeOwned>(&self, url: &str, query: &[(&str, &str)]) -> Option<T> {
        self.send(|| self.0.get(url).query(query)).await?.json().await.ok()
    }

    async fn post<T: serde::de::DeserializeOwned>(&self, url: &str, body: &Value) -> Option<T> {
        self.send(|| self.0.post(url).json(body)).await?.json().await.ok()
    }

    /// Project metadata in batches: one request per 100 projects.
    pub(crate) async fn projects(&self, ids: &[String]) -> HashMap<String, Project> {
        let mut found = HashMap::new();
        for chunk in ids.chunks(100) {
            let list = serde_json::to_string(chunk).unwrap_or_default();
            let batch: Vec<Project> = self.json(&format!("{API}/v2/projects"), &[("ids", &list)]).await.unwrap_or_default();
            found.extend(batch.into_iter().map(|p| (p.id.clone(), p)));
        }
        found
    }

    pub async fn project(&self, id: &str) -> Option<Project> {
        if !valid_id(id) {
            return None;
        }
        self.json(&format!("{API}/v2/project/{id}"), &[]).await
    }

    /// Release game versions (newest first) and loaders (by popularity) for the pickers.
    pub async fn tags(&self) -> (Vec<String>, Vec<String>) {
        let games: Vec<Value> = self.json(&format!("{API}/v2/tag/game_version"), &[]).await.unwrap_or_default();
        let loaders: Vec<Value> = self.json(&format!("{API}/v2/tag/loader"), &[]).await.unwrap_or_default();
        let versions = games.iter()
            .filter(|v| v["version_type"] == "release")
            .filter_map(|v| v["version"].as_str().map(String::from))
            .collect();
        let mut names: Vec<String> = loaders.iter().filter_map(|l| l["name"].as_str().map(String::from)).collect();
        names.sort_by_key(|n| (LOADER_POPULARITY.iter().position(|p| p == n).unwrap_or(usize::MAX), n.clone()));
        (versions, names)
    }

    /// Projects of one type ("modpack", "mod"), any of `loaders`. An empty query lists the most downloaded.
    pub async fn search(&self, query: &str, kind: &str, mc: &str, loaders: &[String]) -> Option<Vec<Hit>> {
        let mut facets = vec![vec![format!("project_type:{kind}")]];
        if !loaders.is_empty() {
            facets.push(loaders.iter().map(|l| format!("categories:{l}")).collect());
        }
        if !mc.trim().is_empty() {
            facets.push(vec![format!("versions:{}", mc.trim())]);
        }
        let facets = json!(facets).to_string();
        let index = if query.trim().is_empty() { "downloads" } else { "relevance" };
        #[derive(Deserialize)]
        struct Page { hits: Vec<Hit> }
        let page: Page = self.json(&format!("{API}/v2/search"), &[("query", query.trim()), ("facets", &facets), ("index", index), ("limit", "40")]).await?;
        Some(page.hits)
    }

    /// Versions of a project, optionally only for one game version and some loaders.
    pub async fn versions(&self, project: &str, mc: &str, loaders: &[String]) -> Option<Vec<Version>> {
        if !valid_id(project) {
            return None;
        }
        let mut query = vec![("include_changelog", "false".to_string())];
        if !mc.is_empty() {
            query.push(("game_versions", json!([mc]).to_string()));
        }
        if !loaders.is_empty() {
            query.push(("loaders", json!(loaders).to_string()));
        }
        let query: Vec<(&str, &str)> = query.iter().map(|(k, v)| (*k, v.as_str())).collect();
        self.json(&format!("{API}/v2/project/{project}/version"), &query).await
    }

    pub async fn version(&self, id: &str) -> Option<Version> {
        if !valid_id(id) {
            return None;
        }
        self.json(&format!("{API}/v2/version/{id}"), &[]).await
    }

    /// The version each installed file (by SHA-512) belongs to.
    pub(crate) async fn identify(&self, hashes: &[String]) -> Option<HashMap<String, Version>> {
        if hashes.is_empty() {
            return Some(HashMap::new());
        }
        self.post(&format!("{API}/v2/version_files"), &json!({ "hashes": hashes, "algorithm": "sha512" })).await
    }

    /// The newest version of each installed file's project for this game, by SHA-512.
    pub(crate) async fn latest_for(&self, hashes: &[String], mc: &str, loaders: &[String]) -> Option<HashMap<String, Version>> {
        if hashes.is_empty() {
            return Some(HashMap::new());
        }
        let body = json!({ "hashes": hashes, "algorithm": "sha512", "loaders": loaders, "game_versions": [mc] });
        self.post(&format!("{API}/v2/version_files/update"), &body).await
    }

    /// Streams to disk and verifies the SHA-512 published by Modrinth. Only Modrinth's CDN.
    pub(crate) async fn download(&self, file: &VersionFile, dest: &Path, cancel: &AtomicBool) -> bool {
        if !file.url.starts_with(CDN) {
            return false;
        }
        let ok = async {
            tokio::fs::create_dir_all(dest.parent()?).await.ok()?;
            let mut response = self.send(|| self.0.get(&file.url)).await?;
            let mut out = tokio::fs::File::create(dest).await.ok()?;
            let mut hasher = Sha512::new();
            while let Some(chunk) = response.chunk().await.ok()? {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                hasher.update(&chunk);
                out.write_all(&chunk).await.ok()?;
            }
            out.flush().await.ok()?;
            let digest = hex(&hasher.finalize());
            file.hashes.get("sha512").is_none_or(|h| h.eq_ignore_ascii_case(&digest)).then_some(())
        }.await.is_some();
        if !ok {
            let _ = tokio::fs::remove_file(dest).await;
        }
        ok
    }
}

impl Default for Client {
    fn default() -> Self { Client::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(mc: &str, loaders: &[&str], kind: &str, date: &str) -> Version {
        serde_json::from_value(json!({ "game_versions": [mc], "loaders": loaders, "version_type": kind, "date_published": date })).unwrap()
    }

    #[test]
    fn rules() {
        assert_eq!(modrinth_id("https://modrinth.com/collection/N6yU1DBr?x=1", "collection").as_deref(), Some("N6yU1DBr"));
        assert_eq!(modrinth_id("https://modrinth.com/modpack/fabulously-optimized/versions", "modpack").as_deref(), Some("fabulously-optimized"));
        assert_eq!(modrinth_id(" N6yU1DBr ", "collection").as_deref(), Some("N6yU1DBr"));
        assert_eq!(modrinth_id("../x", "collection"), None);
        assert_eq!(sanitize("../a:b. "), ".._a_b");
        assert_eq!(sanitize(".."), "modrinth");
        assert_eq!(sanitize("con.jar"), "_con.jar");
        assert_eq!(folder_for("mod", &["Paper".into()]), "plugins");
        assert_eq!(folder_for("mod", &["datapack".into()]), "datapacks");
        assert_eq!(folder_for("shader", &[]), "shaderpacks");
        assert_eq!(loaders_for("Quilt"), ["quilt", "fabric"]);
        assert!(loaders_for(" ").is_empty());

        let list = [v("1.21", &["fabric"], "release", "1"), v("1.21", &["fabric"], "beta", "2"), v("1.21", &["paper"], "release", "3")];
        assert_eq!(pick_version(&list, "1.21", "Fabric", "mod", true).unwrap().date_published, "1");
        assert_eq!(pick_version(&list, "1.21", "fabric", "mod", false).unwrap().date_published, "2");
        assert_eq!(pick_version(&list, "1.21", "forge", "mod", true).unwrap().date_published, "3");
        assert!(pick_version(&list, "1.20", "fabric", "mod", true).is_none());
        assert!(pick_version(&list, "1.21", "fabric", "resourcepack", true).is_none());
    }

    #[test]
    fn never_overwrites() {
        let dir = std::env::temp_dir();
        let first = free_path(&dir, "mrm-test.tmp");
        fs::write(&first, "x").unwrap();
        let second = free_path(&dir, "mrm-test.tmp");
        fs::remove_file(&first).unwrap();
        assert_ne!(first, second);
        assert!(second.ends_with("mrm-test (2).tmp"), "{second:?}");
    }
}
