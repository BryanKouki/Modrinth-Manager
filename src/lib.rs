//! Core download logic shared by the GUI and the CLI.
//!
//! Network: api.modrinth.com and cdn.modrinth.com, plus the official loader
//! metadata services only while exporting a .mrpack. Nothing is executed.

use futures_util::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha512};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

const API: &str = "https://api.modrinth.com";
const USER_AGENT: &str = concat!("BryanKouki/ModrinthCollectionDownloader/", env!("CARGO_PKG_VERSION"), " (github.com/BryanKouki)");
const PLUGIN_LOADERS: [&str; 9] = ["bukkit", "spigot", "paper", "purpur", "folia", "sponge", "velocity", "waterfall", "bungeecord"];
pub mod doctor;

pub const LOADER_POPULARITY: [&str; 14] = ["neoforge", "fabric", "forge", "quilt", "paper", "spigot", "purpur", "bukkit", "folia", "sponge", "velocity", "waterfall", "bungeecord", "datapack"];

#[derive(Clone, Copy, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Lang { #[default] En, Pt }

impl Lang {
    pub fn t(self, en: &'static str, pt: &'static str) -> &'static str {
        if self == Lang::Pt { pt } else { en }
    }
}

#[derive(Clone, Copy, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum SaveMode { #[default] Folder, Zip, Mrpack }

#[derive(Clone, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Options {
    pub collection: String,
    pub mc_version: String,
    pub loader: String,
    pub include_mods: bool,
    pub include_resourcepacks: bool,
    pub include_shaders: bool,
    pub dependencies: bool,
    pub prefer_stable: bool,
    pub save_mode: SaveMode,
    pub destination: String,
    pub excluded: HashSet<String>,
    pub workers: usize,
    pub lang: Lang,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            collection: String::new(), mc_version: String::new(), loader: String::new(),
            include_mods: true, include_resourcepacks: true, include_shaders: true,
            dependencies: true, prefer_stable: true, save_mode: SaveMode::Folder,
            destination: String::new(), excluded: HashSet::new(), workers: 8, lang: Lang::En,
        }
    }
}

#[derive(Serialize)]
pub struct Problem { pub name: String, pub reason: String }

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub output_path: String,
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

#[derive(Deserialize, Clone)]
pub struct Version {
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

#[derive(Deserialize, Clone)]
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

#[derive(Deserialize, Clone)]
pub struct Dependency {
    pub project_id: Option<String>,
    #[serde(default)]
    pub dependency_type: String,
}

#[derive(Serialize)]
pub struct Item { pub id: String, pub slug: String, pub name: String, pub kind: String }

#[derive(Deserialize)]
struct Collection {
    name: Option<String>,
    #[serde(default)]
    projects: Vec<String>,
}

// -- pure rules ---------------------------------------------------------------

pub fn collection_id(input: &str) -> Option<String> {
    let s = input.trim();
    let s = s.split_once("modrinth.com/collection/").map_or(s, |(_, rest)| rest);
    let id = s.split(['/', '?', '#']).next().unwrap_or("");
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).then(|| id.to_string())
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
        "" => "modrinth-collection".into(),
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

pub fn pick_version<'a>(versions: &'a [Version], mc: &str, loader: &str, project_type: &str, prefer_stable: bool) -> Option<&'a Version> {
    let same: Vec<&Version> = versions.iter().filter(|v| v.game_versions.iter().any(|g| g == mc)).collect();
    let has = |v: &Version, name: &str| v.loaders.iter().any(|l| l.eq_ignore_ascii_case(name));
    let candidates: Vec<&Version> = match project_type {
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
    };
    let newest = |releases_only: bool| {
        candidates.iter().copied()
            .filter(|v| !releases_only || v.version_type == "release")
            .max_by(|a, b| a.date_published.cmp(&b.date_published))
    };
    prefer_stable.then(|| newest(true)).flatten().or_else(|| newest(false))
}

fn category_allowed(project_type: &str, o: &Options) -> bool {
    match project_type {
        "shader" => o.include_shaders,
        "resourcepack" => o.include_resourcepacks,
        _ => o.include_mods,
    }
}

fn not_found(l: Lang) -> &'static str {
    l.t("project not found (removed or network error)", "projeto não encontrado (removido ou erro de rede)")
}

fn no_list(l: Lang) -> &'static str {
    l.t("could not list versions", "não foi possível listar as versões")
}

fn no_version(o: &Options) -> String {
    format!("{} Minecraft {} / {}", o.lang.t("no version for", "sem versão para"), o.mc_version, o.loader)
}

pub fn mrpack_key(loader: &str) -> Option<&'static str> {
    match loader.to_lowercase().as_str() {
        "fabric" => Some("fabric-loader"),
        "quilt" => Some("quilt-loader"),
        "forge" => Some("forge"),
        "neoforge" => Some("neoforge"),
        _ => None,
    }
}

/// NeoForge versions mirror Minecraft: 1.21.1 -> "21.1.", 26.1 -> "26.1.0.".
pub fn neoforge_prefix(mc: &str) -> String {
    match mc.strip_prefix("1.") {
        Some(rest) if rest.contains('.') => format!("{rest}."),
        Some(rest) => format!("{rest}.0."),
        None if mc.matches('.').count() == 1 => format!("{mc}.0."),
        None => format!("{mc}."),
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

    /// GET with retries on rate limit (429), server errors and network errors.
    async fn get(&self, url: &str, query: &[(&str, &str)]) -> Option<reqwest::Response> {
        for attempt in 1..=4u64 {
            let wait = match self.0.get(url).query(query).send().await {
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

    async fn json<T: serde::de::DeserializeOwned>(&self, url: &str, query: &[(&str, &str)]) -> Option<T> {
        self.get(url, query).await?.json().await.ok()
    }

    async fn collection(&self, input: &str, lang: Lang) -> Result<(String, Collection), String> {
        let missing = || lang.t("Collection not found or unreachable.", "Coleção não encontrada ou inacessível.").to_string();
        let id = collection_id(input).ok_or_else(missing)?;
        let collection: Collection = self.json(&format!("{API}/v3/collection/{id}"), &[]).await.ok_or_else(missing)?;
        if collection.projects.is_empty() {
            return Err(lang.t("This collection is empty.", "Esta coleção está vazia.").into());
        }
        Ok((id, collection))
    }

    /// Project metadata in batches: one request per 100 projects.
    async fn projects(&self, ids: &[String]) -> HashMap<String, Project> {
        let mut found = HashMap::new();
        for chunk in ids.chunks(100) {
            let list = serde_json::to_string(chunk).unwrap_or_default();
            let batch: Vec<Project> = self.json(&format!("{API}/v2/projects"), &[("ids", &list)]).await.unwrap_or_default();
            found.extend(batch.into_iter().map(|p| (p.id.clone(), p)));
        }
        found
    }

    pub async fn items(&self, input: &str, lang: Lang) -> Result<Vec<Item>, String> {
        let (_, collection) = self.collection(input, lang).await?;
        let mut projects = self.projects(&collection.projects).await;
        Ok(collection.projects.into_iter().map(|id| match projects.remove(&id) {
            Some(p) => Item { slug: p.slug.clone().unwrap_or_default(), name: p.name(), kind: p.project_type, id },
            None => Item { slug: String::new(), name: id.clone(), kind: "mod".into(), id },
        }).collect())
    }

    /// Release game versions and loaders (by popularity) for the pickers.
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

    /// The version a download would use; Err when the list could not be fetched.
    async fn resolve(&self, project: &Project, o: &Options) -> Result<Option<Version>, ()> {
        // The project already lists its game versions: no request when the target is absent.
        if !project.game_versions.is_empty() && !project.game_versions.contains(&o.mc_version) {
            return Ok(None);
        }
        let games = json!([o.mc_version]).to_string();
        let url = format!("{API}/v2/project/{}/version", project.id);
        let versions: Vec<Version> = self.json(&url, &[("game_versions", &games), ("include_changelog", "false")]).await.ok_or(())?;
        Ok(pick_version(&versions, &o.mc_version, &o.loader, &project.project_type, o.prefer_stable).cloned())
    }

    async fn loader_version(&self, loader: &str, mc: &str) -> Option<String> {
        match loader.to_lowercase().as_str() {
            "fabric" => {
                let v: Vec<Value> = self.json("https://meta.fabricmc.net/v2/versions/loader", &[]).await?;
                v.iter().find(|x| x["stable"] == true).or(v.first())?["version"].as_str().map(String::from)
            }
            "quilt" => {
                let v: Vec<Value> = self.json("https://meta.quiltmc.org/v3/versions/loader", &[]).await?;
                // Newest first, but betas lead the list: take the first plain release.
                v.iter().filter_map(|x| x["version"].as_str()).find(|s| !s.contains('-')).map(String::from)
            }
            "forge" => {
                let v: Value = self.json("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json", &[]).await?;
                ["recommended", "latest"].iter().find_map(|k| v["promos"][format!("{mc}-{k}")].as_str().map(String::from))
            }
            "neoforge" => {
                let v: Value = self.json("https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge", &[]).await?;
                let prefix = neoforge_prefix(mc);
                let all: Vec<&str> = v["versions"].as_array()?.iter().filter_map(|x| x.as_str()).filter(|s| s.starts_with(&prefix)).collect();
                all.iter().rev().find(|s| !s.contains('-')).or(all.last()).map(|s| s.to_string())
            }
            _ => None,
        }
    }

    /// Streams to disk and verifies the SHA-512 published by Modrinth.
    async fn download(&self, file: &VersionFile, dest: &Path, cancel: &AtomicBool) -> bool {
        if !file.url.starts_with("https://cdn.modrinth.com/") {
            return false;
        }
        let ok = async {
            tokio::fs::create_dir_all(dest.parent()?).await.ok()?;
            let mut response = self.get(&file.url, &[]).await?;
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
            let digest: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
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

// -- orchestration ------------------------------------------------------------

enum Outcome {
    Success(String, Option<Value>),
    Failed(Problem),
    Incompatible(Problem),
    Skipped(String),
    Cancelled,
}

struct Job { id: String, parent: Option<String> }

/// Removes the staging folder on every exit path.
struct Staging(PathBuf);
impl Drop for Staging {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

/// Resolves and fetches one project. Returns the outcome and its required dependencies.
async fn process(
    client: &Client, o: &Options, job: &Job, project: Option<Project>, work: &Path,
    cancel: &AtomicBool, emit: &(dyn Fn(Event) + Send + Sync),
) -> (Outcome, Vec<Job>) {
    let l = o.lang;
    let log = |level, text: String| {
        let message = match &job.parent {
            Some(p) => format!("  [{} {p}] {text}", l.t("dependency of", "dependência de")),
            None => text,
        };
        emit(Event::Log { level, message });
    };
    if cancel.load(Ordering::Relaxed) {
        return (Outcome::Cancelled, vec![]);
    }
    let fail = |name: String, reason: &str| {
        log("fail", format!("{name}: {reason}"));
        (Outcome::Failed(Problem { name, reason: reason.into() }), vec![])
    };
    let Some(project) = project else {
        return fail(job.id.clone(), not_found(l));
    };
    let name = project.name();
    let chosen = match client.resolve(&project, o).await {
        Ok(Some(version)) => version,
        Ok(None) => {
            let reason = no_version(o);
            log("warn", format!("{name}: {reason}"));
            return (Outcome::Incompatible(Problem { name, reason }), vec![]);
        }
        Err(()) => return fail(name, no_list(l)),
    };
    let deps: Vec<Job> = chosen.dependencies.iter()
        .filter(|d| o.dependencies && d.dependency_type == "required")
        .filter_map(|d| d.project_id.clone())
        .map(|id| Job { id, parent: Some(name.clone()) })
        .collect();
    let Some(file) = chosen.files.iter().find(|f| f.primary).or(chosen.files.first()) else {
        let (outcome, _) = fail(name, l.t("version has no file", "versão sem arquivo"));
        return (outcome, deps);
    };
    let folder = folder_for(&project.project_type, &chosen.loaders);
    // The file name comes from the network: never let it escape the folder.
    let filename = sanitize(&file.filename);

    if o.save_mode == SaveMode::Mrpack {
        if matches!(folder, "plugins" | "datapacks") {
            log("muted", format!("{name}: {} .mrpack ({folder})", l.t("not supported in", "não suportado em")));
            return (Outcome::Skipped(name), deps);
        }
        let env = |side: &Option<String>| match side.as_deref() {
            Some(s @ ("optional" | "unsupported")) => s.to_string(),
            _ => "required".to_string(),
        };
        let hashes: HashMap<_, _> = file.hashes.iter().filter(|(k, _)| matches!(k.as_str(), "sha1" | "sha512")).collect();
        let entry = json!({
            "path": format!("{folder}/{filename}"),
            "hashes": hashes,
            "env": { "client": env(&project.client_side), "server": env(&project.server_side) },
            "downloads": [file.url],
            "fileSize": file.size,
        });
        log("ok", format!("{name}: {}", l.t("added to the pack", "adicionado ao pacote")));
        return (Outcome::Success(name, Some(entry)), deps);
    }

    if client.download(file, &work.join(folder).join(&filename), cancel).await {
        log("ok", format!("{name} -> {folder}/{filename}"));
        (Outcome::Success(name, None), deps)
    } else if cancel.load(Ordering::Relaxed) {
        (Outcome::Cancelled, vec![])
    } else {
        let (outcome, _) = fail(name, l.t("download failed or checksum mismatch", "falha no download ou checksum diferente"));
        (outcome, deps)
    }
}

fn zip_dir(source: &Path, root: &str, dest: &Path) -> std::io::Result<()> {
    // Jars and packs are already compressed, so Stored is much faster for the same size.
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(true);
    let mut zip = zip::ZipWriter::new(fs::File::create_new(dest)?);
    let mut stack = vec![(source.to_path_buf(), root.to_string())];
    while let Some((dir, prefix)) = stack.pop() {
        zip.add_directory(format!("{prefix}/"), options)?;
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = format!("{prefix}/{}", entry.file_name().to_string_lossy());
            if entry.file_type()?.is_dir() {
                stack.push((entry.path(), name));
            } else {
                zip.start_file(name, options)?;
                std::io::copy(&mut fs::File::open(entry.path())?, &mut zip)?;
            }
        }
    }
    zip.finish()?;
    Ok(())
}

fn write_mrpack(index: &Value, dest: &Path) -> std::io::Result<()> {
    let mut zip = zip::ZipWriter::new(fs::File::create_new(dest)?);
    zip.start_file("modrinth.index.json", zip::write::SimpleFileOptions::default())?;
    zip.write_all(serde_json::to_string_pretty(index)?.as_bytes())?;
    zip.finish()?;
    Ok(())
}

pub async fn run(o: Options, cancel: &AtomicBool, emit: &(dyn Fn(Event) + Send + Sync)) -> Result<Report, String> {
    let l = o.lang;
    let client = Client::new();
    let log = |level, message: String| emit(Event::Log { level, message });
    let io_error = |e: std::io::Error| format!("{}: {e}", l.t("Could not save", "Não foi possível salvar"));

    if o.save_mode == SaveMode::Mrpack && mrpack_key(&o.loader).is_none() {
        return Err(l.t(".mrpack only supports fabric, forge, neoforge or quilt.", ".mrpack só aceita fabric, forge, neoforge ou quilt.").into());
    }
    let (id, collection) = client.collection(&o.collection, l).await?;
    let title = collection.name.clone().unwrap_or_else(|| id.clone());
    let name = sanitize(&title);
    let total = collection.projects.len();
    log("normal", format!("{title}: {total} {}", l.t("items", "itens")));

    let destination = PathBuf::from(&o.destination);
    fs::create_dir_all(&destination).map_err(io_error)?;
    // Staging lives inside the destination, so the final move is an instant rename.
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let staging = Staging(destination.join(format!(".mcd-{}-{nanos}", std::process::id())));
    let work = staging.0.join(&name);
    fs::create_dir_all(&work).map_err(io_error)?;

    let loader_version = match o.save_mode {
        SaveMode::Mrpack => {
            let v = client.loader_version(&o.loader, &o.mc_version).await;
            match &v {
                Some(v) => log("normal", format!("{} {v}", o.loader)),
                None => log("warn", l.t("Loader version unknown; set it in your launcher after importing.", "Versão do loader desconhecida; ajuste no launcher depois de importar.").into()),
            }
            v
        }
        _ => None,
    };

    let mut report = Report::default();
    let mut pack_files = Vec::new();
    let mut seen: HashSet<String> = collection.projects.iter().cloned().collect();

    // Items left out by hand (before any request) or by type are taken out of
    // `seen`, so an included item that requires one still downloads it.
    let mut left_out: Vec<(String, String)> = Vec::new(); // (id, name)
    let mut queue = Vec::new();
    let mut done = 0;
    for id in &collection.projects {
        if o.excluded.contains(id) {
            seen.remove(id);
            left_out.push((id.clone(), id.clone()));
            done += 1;
        } else {
            queue.push(Job { id: id.clone(), parent: None });
        }
    }

    // Breadth-first over dependency levels: one metadata batch per level, files in parallel.
    while !queue.is_empty() && !cancel.load(Ordering::Relaxed) {
        let ids: Vec<String> = queue.iter().map(|j| j.id.clone()).collect();
        let projects = client.projects(&ids).await;
        let mut jobs = Vec::new();
        for job in std::mem::take(&mut queue) {
            match projects.get(&job.id) {
                Some(p) if job.parent.is_none() && !category_allowed(&p.project_type, &o) => {
                    log("muted", format!("{}: {}", p.name(), l.t("type not selected", "tipo não marcado")));
                    seen.remove(&job.id);
                    left_out.push((job.id, p.name()));
                    done += 1;
                }
                _ => jobs.push(job),
            }
        }
        emit(Event::Progress { done, total });
        let mut running = stream::iter(jobs.into_iter().map(|job| {
            let project = projects.get(&job.id).cloned();
            let (client, o, work) = (client.clone(), &o, &work);
            async move {
                let (outcome, deps) = process(&client, o, &job, project, work, cancel, emit).await;
                (job.parent.is_none(), outcome, deps)
            }
        }))
        .buffer_unordered(o.workers.clamp(1, 32));
        let mut next = Vec::new();
        while let Some((top_level, outcome, deps)) = running.next().await {
            match outcome {
                Outcome::Success(n, entry) => { report.success.push(n); pack_files.extend(entry); }
                Outcome::Failed(p) => report.failed.push(p),
                Outcome::Incompatible(p) => report.incompatible.push(p),
                Outcome::Skipped(n) => report.skipped.push(n),
                Outcome::Cancelled => {}
            }
            next.extend(deps.into_iter().filter(|d| seen.insert(d.id.clone())));
            if top_level {
                done += 1;
                emit(Event::Progress { done, total });
            }
        }
        drop(running);
        queue = next;
    }
    // Anything a dependency brought back in is no longer skipped.
    report.skipped.extend(left_out.into_iter().filter(|(id, _)| !seen.contains(id)).map(|(_, name)| name));

    if cancel.load(Ordering::Relaxed) {
        report.cancelled = true;
        log("warn", l.t("Cancelled.", "Cancelado.").into());
        return Ok(report);
    }

    let output = match o.save_mode {
        SaveMode::Folder => {
            let out = unique_path(&destination, &name, "");
            fs::rename(&work, &out).map_err(io_error)?;
            out
        }
        SaveMode::Zip => {
            let out = unique_path(&destination, &name, ".zip");
            zip_dir(&work, &name, &out).map_err(io_error)?;
            out
        }
        SaveMode::Mrpack => {
            let mut deps = serde_json::Map::new();
            deps.insert("minecraft".into(), json!(o.mc_version));
            if let (Some(key), Some(v)) = (mrpack_key(&o.loader), loader_version) {
                deps.insert(key.into(), json!(v));
            }
            pack_files.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
            let index = json!({ "formatVersion": 1, "game": "minecraft", "versionId": "1.0.0", "name": title, "files": pack_files, "dependencies": deps });
            let out = unique_path(&destination, &name, ".mrpack");
            write_mrpack(&index, &out).map_err(io_error)?;
            out
        }
    };
    report.output_path = output.display().to_string();
    log("ok", format!("{} {}", l.t("Saved to", "Salvo em"), report.output_path));
    Ok(report)
}

/// Which selected items have a version for the chosen game version and loader. Downloads nothing.
pub async fn check(o: Options) -> Result<Report, String> {
    let l = o.lang;
    let client = Client::new();
    let (_, collection) = client.collection(&o.collection, l).await?;
    let projects = client.projects(&collection.projects).await;
    let mut report = Report::default();
    let mut lookups = Vec::new();
    for id in &collection.projects {
        let project = projects.get(id);
        match project {
            _ if o.excluded.contains(id) => report.skipped.push(project.map_or(id.clone(), Project::name)),
            Some(p) if !category_allowed(&p.project_type, &o) => report.skipped.push(p.name()),
            Some(p) => lookups.push(p.clone()),
            None => report.failed.push(Problem { name: id.clone(), reason: not_found(l).into() }),
        }
    }
    // Owned items: a closure taking `&Project` would make the future not Send for Tauri.
    let (c, opts) = (&client, &o);
    let results: Vec<_> = stream::iter(lookups.into_iter().map(move |p| async move {
        let result = c.resolve(&p, opts).await;
        (p.name(), result)
    }))
    .buffer_unordered(16)
    .collect()
    .await;
    for (name, result) in results {
        match result {
            Ok(Some(_)) => report.success.push(name),
            Ok(None) => report.incompatible.push(Problem { name, reason: no_version(&o) }),
            Err(()) => report.failed.push(Problem { name, reason: no_list(l).into() }),
        }
    }
    report.success.sort_by_key(|n| n.to_lowercase());
    report.incompatible.sort_by_key(|p| p.name.to_lowercase());
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(mc: &str, loaders: &[&str], kind: &str, date: &str) -> Version {
        serde_json::from_value(json!({ "game_versions": [mc], "loaders": loaders, "version_type": kind, "date_published": date })).unwrap()
    }

    #[test]
    fn rules() {
        assert_eq!(collection_id("https://modrinth.com/collection/N6yU1DBr?x=1").as_deref(), Some("N6yU1DBr"));
        assert_eq!(collection_id(" N6yU1DBr ").as_deref(), Some("N6yU1DBr"));
        assert_eq!(collection_id("../x"), None);
        assert_eq!(sanitize("../a:b. "), ".._a_b");
        assert_eq!(sanitize(".."), "modrinth-collection");
        assert_eq!(sanitize("con.jar"), "_con.jar");
        assert_eq!(folder_for("mod", &["Paper".into()]), "plugins");
        assert_eq!(folder_for("mod", &["datapack".into()]), "datapacks");
        assert_eq!(folder_for("shader", &[]), "shaderpacks");
        assert_eq!(neoforge_prefix("1.21.1"), "21.1.");
        assert_eq!(neoforge_prefix("1.21"), "21.0.");
        assert_eq!(neoforge_prefix("26.1"), "26.1.0.");
        assert_eq!(neoforge_prefix("26.1.2"), "26.1.2.");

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
        let first = unique_path(&dir, "mcd-test", ".tmp");
        fs::write(&first, "x").unwrap();
        let second = unique_path(&dir, "mcd-test", ".tmp");
        fs::remove_file(&first).unwrap();
        assert_ne!(first, second);
    }
}
