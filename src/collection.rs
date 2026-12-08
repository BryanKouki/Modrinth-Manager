//! Collections: download every item of a public Modrinth collection into sorted
//! folders, a .zip or a .mrpack. This was the whole program before 3.0.

use crate::{folder_for, modrinth_id, pick_version, usable, sanitize, unique_path, Client, Event, Lang, Problem, Project, Report, Staging, Version, API};
use futures_util::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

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
pub struct Item { pub id: String, pub slug: String, pub name: String, pub kind: String }

#[derive(Deserialize)]
struct Collection {
    name: Option<String>,
    #[serde(default)]
    projects: Vec<String>,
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

async fn collection(client: &Client, input: &str, lang: Lang) -> Result<(String, Collection), String> {
    let missing = || lang.t("Collection not found or unreachable.", "Coleção não encontrada ou inacessível.").to_string();
    let id = modrinth_id(input, "collection").ok_or_else(missing)?;
    let collection: Collection = client.json(&format!("{API}/v3/collection/{id}"), &[]).await.ok_or_else(missing)?;
    if collection.projects.is_empty() {
        return Err(lang.t("This collection is empty.", "Esta coleção está vazia.").into());
    }
    Ok((id, collection))
}

pub async fn items(input: &str, lang: Lang) -> Result<Vec<Item>, String> {
    let client = Client::new();
    let (_, collection) = collection(&client, input, lang).await?;
    let mut projects = client.projects(&collection.projects).await;
    Ok(collection.projects.into_iter().map(|id| match projects.remove(&id) {
        Some(p) => Item { slug: p.slug.clone().unwrap_or_default(), name: p.name(), kind: p.project_type, id },
        None => Item { slug: String::new(), name: id.clone(), kind: "mod".into(), id },
    }).collect())
}

/// The version a download would use; Err when the list could not be fetched.
async fn resolve(client: &Client, project: &Project, o: &Options) -> Result<Option<Version>, ()> {
    // The project already lists its game versions: no request when the target is absent.
    if !project.game_versions.is_empty() && !project.game_versions.contains(&o.mc_version) {
        return Ok(None);
    }
    let versions = client.versions(&project.id, &o.mc_version, &[]).await.ok_or(())?;
    Ok(pick_version(&versions, &o.mc_version, &o.loader, &project.project_type, o.prefer_stable).cloned())
}

async fn loader_version(client: &Client, loader: &str, mc: &str) -> Option<String> {
    match loader.to_lowercase().as_str() {
        "fabric" => {
            let v: Vec<Value> = client.json("https://meta.fabricmc.net/v2/versions/loader", &[]).await?;
            v.iter().find(|x| x["stable"] == true).or(v.first())?["version"].as_str().map(String::from)
        }
        "quilt" => {
            let v: Vec<Value> = client.json("https://meta.quiltmc.org/v3/versions/loader", &[]).await?;
            // Newest first, but betas lead the list: take the first plain release.
            v.iter().filter_map(|x| x["version"].as_str()).find(|s| !s.contains('-')).map(String::from)
        }
        "forge" => {
            let v: Value = client.json("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json", &[]).await?;
            ["recommended", "latest"].iter().find_map(|k| v["promos"][format!("{mc}-{k}")].as_str().map(String::from))
        }
        "neoforge" => {
            let v: Value = client.json("https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge", &[]).await?;
            let prefix = neoforge_prefix(mc);
            let all: Vec<&str> = v["versions"].as_array()?.iter().filter_map(|x| x.as_str()).filter(|s| s.starts_with(&prefix)).collect();
            all.iter().rev().find(|s| !s.contains('-')).or(all.last()).map(|s| s.to_string())
        }
        _ => None,
    }
}

enum Outcome {
    Success(String, Option<Value>),
    Failed(Problem),
    Incompatible(Problem),
    Skipped(String),
    Cancelled,
}

struct Job { id: String, parent: Option<String> }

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
    let chosen = match resolve(client, &project, o).await {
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
    let Some(file) = chosen.primary() else {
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
    let (id, collection) = collection(&client, &o.collection, l).await?;
    let title = collection.name.clone().unwrap_or_else(|| id.clone());
    let name = sanitize(&title);
    let total = collection.projects.len();
    log("normal", format!("{title}: {total} {}", l.t("items", "itens")));

    let destination = PathBuf::from(&o.destination);
    fs::create_dir_all(&destination).map_err(io_error)?;
    let staging = Staging::new(&destination).map_err(io_error)?;
    let work = staging.0.join(&name);
    fs::create_dir_all(&work).map_err(io_error)?;

    let loader_version = match o.save_mode {
        SaveMode::Mrpack => {
            let v = loader_version(&client, &o.loader, &o.mc_version).await;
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

/// The selected items of a collection; the rest go into `report` as skipped or failed.
async fn selected(client: &Client, o: &Options, report: &mut Report) -> Result<Vec<Project>, String> {
    let (_, collection) = collection(client, &o.collection, o.lang).await?;
    let projects = client.projects(&collection.projects).await;
    let mut lookups = Vec::new();
    for id in &collection.projects {
        let project = projects.get(id);
        match project {
            _ if o.excluded.contains(id) => report.skipped.push(project.map_or(id.clone(), Project::name)),
            Some(p) if !category_allowed(&p.project_type, o) => report.skipped.push(p.name()),
            Some(p) => lookups.push(p.clone()),
            None => report.failed.push(Problem { name: id.clone(), reason: not_found(o.lang).into() }),
        }
    }
    Ok(lookups)
}

/// Which selected items have a version for the chosen game version and loader. Downloads nothing.
pub async fn check(o: Options) -> Result<Report, String> {
    let l = o.lang;
    let client = Client::new();
    let mut report = Report::default();
    let lookups = selected(&client, &o, &mut report).await?;
    // Owned items: a closure taking `&Project` would make the future not Send for Tauri.
    let (c, opts) = (&client, &o);
    let results: Vec<_> = stream::iter(lookups.into_iter().map(move |p| async move {
        let result = resolve(c, &p, opts).await;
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

#[derive(Serialize)]
pub struct Support {
    pub name: String,
    /// Game version -> best channel a download could use there: 3 release, 2 beta, 1 alpha.
    pub versions: HashMap<String, u8>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Coverage {
    /// Minecraft releases, newest first.
    pub game_versions: Vec<String>,
    pub items: Vec<Support>,
    /// Unselected items (skipped) and items whose versions could not be read (failed).
    pub report: Report,
}

fn channel(version_type: &str) -> u8 {
    match version_type { "release" => 3, "beta" => 2, _ => 1 }
}

/// For each game version, the best channel among the versions a download could use.
pub fn support(versions: &[Version], loader: &str, project_type: &str) -> HashMap<String, u8> {
    let games: HashSet<&String> = versions.iter().flat_map(|v| &v.game_versions).collect();
    games.into_iter()
        .filter_map(|mc| {
            let best = usable(versions, mc, loader, project_type).iter().map(|v| channel(&v.version_type)).max()?;
            Some((mc.clone(), best))
        })
        .collect()
}

/// Every game version each selected item supports, so the UI can find the newest version
/// the whole collection runs on. Downloads nothing.
pub async fn coverage(o: Options, emit: &(dyn Fn(Event) + Send + Sync)) -> Result<Coverage, String> {
    let l = o.lang;
    let client = Client::new();
    let mut report = Report::default();
    let lookups = selected(&client, &o, &mut report).await?;
    let (game_versions, _) = client.tags().await;
    if game_versions.is_empty() {
        return Err(l.t("Could not read the Minecraft versions.", "Não foi possível ler as versões do Minecraft.").into());
    }
    let total = lookups.len();
    let (c, loader) = (&client, o.loader.as_str());
    let mut running = stream::iter(lookups.into_iter().map(move |p| async move {
        let versions = c.versions(&p.id, "", &[]).await;
        (p.name(), versions.map(|v| support(&v, loader, &p.project_type)))
    }))
    .buffer_unordered(16);
    let mut items = Vec::new();
    while let Some((name, found)) = running.next().await {
        match found {
            Some(versions) => items.push(Support { name, versions }),
            None => report.failed.push(Problem { name, reason: no_list(l).into() }),
        }
        emit(Event::Progress { done: items.len() + report.failed.len(), total });
    }
    items.sort_by_key(|i| i.name.to_lowercase());
    Ok(Coverage { game_versions, items, report })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn support_per_game_version() {
        let v = |game: &[&str], loaders: &[&str], kind: &str| Version {
            game_versions: game.iter().map(|s| s.to_string()).collect(),
            loaders: loaders.iter().map(|s| s.to_string()).collect(),
            version_type: kind.into(),
            ..serde_json::from_str("{}").unwrap()
        };
        let versions = [
            v(&["1.21.11"], &["fabric"], "release"),
            v(&["1.21.11", "26.1"], &["fabric"], "alpha"),
            v(&["26.1"], &["fabric"], "beta"),
            v(&["26.2"], &["neoforge"], "release"),
            v(&["26.3"], &["datapack"], "release"),
        ];
        let s = support(&versions, "fabric", "mod");
        assert_eq!(s.get("1.21.11"), Some(&3));
        assert_eq!(s.get("26.1"), Some(&2), "best channel wins, not the newest upload");
        assert_eq!(s.get("26.2"), None, "another loader does not count");
        assert_eq!(s.get("26.3"), Some(&3), "datapacks run on any loader, as in a download");
        assert_eq!(support(&versions, "neoforge", "shader").len(), 4, "shaders ignore the loader");
    }

    /// Real network: run with `cargo test -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_coverage() {
        let o = Options { collection: "N6yU1DBr".into(), loader: "neoforge".into(), ..Options::default() };
        let c = coverage(o, &|_| {}).await.unwrap();
        assert!(c.game_versions.len() > 50 && c.game_versions.iter().all(|v| !v.contains("snapshot")));
        assert!(!c.items.is_empty() && c.report.failed.is_empty());
        for mc in c.game_versions.iter().take(8) {
            let missing = c.items.iter().filter(|i| !i.versions.contains_key(mc)).count();
            println!("{mc}: {} of {}", c.items.len() - missing, c.items.len());
        }
        println!("JSON {}", serde_json::to_string(&c).unwrap());
    }

    #[test]
    fn neoforge_versions() {
        assert_eq!(neoforge_prefix("1.21.1"), "21.1.");
        assert_eq!(neoforge_prefix("1.21"), "21.0.");
        assert_eq!(neoforge_prefix("26.1"), "26.1.0.");
        assert_eq!(neoforge_prefix("26.1.2"), "26.1.2.");
        assert_eq!(mrpack_key("NeoForge"), Some("neoforge"));
        assert_eq!(mrpack_key("paper"), None);
    }
}
