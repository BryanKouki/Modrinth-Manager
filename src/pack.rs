//! Modpacks: install a Modrinth .mrpack into a new, ready-to-play game folder, or
//! straight into Prism Launcher as a new instance.

use crate::{newest, prism, sanitize, unique_path, Client, Event, Lang, Problem, Report, Staging, VersionFile, CDN};
use futures_util::stream::{self, StreamExt};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::io::{BufReader, Read, Seek};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use zip::ZipArchive;

#[derive(Deserialize)]
struct Index {
    name: Option<String>,
    #[serde(rename = "versionId", default)]
    version_id: String,
    #[serde(default)]
    files: Vec<PackFile>,
    #[serde(default)]
    dependencies: HashMap<String, String>,
}

#[derive(Deserialize)]
struct PackFile {
    path: String,
    #[serde(default)]
    hashes: HashMap<String, String>,
    env: Option<Env>,
    #[serde(default)]
    downloads: Vec<String>,
    #[serde(rename = "fileSize", default)]
    file_size: u64,
}

#[derive(Deserialize)]
struct Env {
    #[serde(default)]
    client: String,
}

/// A relative path from a pack that stays inside the folder it is joined to: every
/// part is a plain, safe file name (no "..", drive, root, reserved name or ":").
pub fn safe_path(path: &str) -> Option<PathBuf> {
    let p = Path::new(path);
    let safe = p.components().all(|c| matches!(c, Component::Normal(s) if s.to_str().is_some_and(|s| sanitize(s) == s)));
    (safe && p.components().next().is_some()).then(|| p.to_path_buf())
}

/// "Minecraft 1.21.1, Fabric Loader 0.16.9" from the pack's dependencies.
fn requirement(deps: &HashMap<String, String>) -> String {
    let names = [("minecraft", "Minecraft"), ("fabric-loader", "Fabric Loader"), ("quilt-loader", "Quilt Loader"), ("neoforge", "NeoForge"), ("forge", "Forge")];
    names.iter().filter_map(|(key, label)| deps.get(*key).map(|v| format!("{label} {v}"))).collect::<Vec<_>>().join(", ")
}

/// The newest stable version of a modpack (or the newest at all), optionally for one game version.
pub async fn newest_version(project: &str, mc: &str) -> Option<String> {
    let versions = Client::new().versions(project, mc, &[]).await?;
    newest(versions.iter(), true).map(|v| v.id.clone())
}

/// Copies the entries under `prefix` into `dest`. Entries that would land outside it are left out.
fn extract<R: Read + Seek>(zip: &mut ZipArchive<R>, prefix: &str, dest: &Path) -> std::io::Result<usize> {
    let mut count = 0;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(std::io::Error::other)?;
        let Some(rel) = entry.name().strip_prefix(prefix).and_then(safe_path) else { continue };
        let target = dest.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
        } else {
            fs::create_dir_all(target.parent().unwrap_or(dest))?;
            std::io::copy(&mut entry, &mut fs::File::create(&target)?)?;
            count += 1;
        }
    }
    Ok(count)
}

/// Installs a modpack into a new folder inside `destination`; inside Prism's instances
/// folder it becomes a Prism instance. `source` is a Modrinth version ID or the path of
/// a .mrpack file. Server-only files are left out.
pub async fn install(source: &str, destination: &str, l: Lang, cancel: &AtomicBool, emit: &(dyn Fn(Event) + Send + Sync)) -> Result<Report, String> {
    let client = Client::new();
    let log = |level, message: String| emit(Event::Log { level, message });
    let io_error = |e: std::io::Error| format!("{}: {e}", l.t("Could not save", "Não foi possível salvar"));
    let not_pack = || l.t("This is not a Modrinth modpack (.mrpack).", "Isto não é um modpack do Modrinth (.mrpack).").to_string();

    let destination = PathBuf::from(destination);
    fs::create_dir_all(&destination).map_err(io_error)?;
    let staging = Staging::new(&destination).map_err(io_error)?;

    let mut pack = PathBuf::from(source);
    if !pack.is_file() {
        let version = client.version(source).await
            .ok_or_else(|| l.t("Modpack version not found or unreachable.", "Versão do modpack não encontrada ou inacessível.").to_string())?;
        let file = version.files.iter().find(|f| f.filename.ends_with(".mrpack"))
            .ok_or_else(|| l.t("This version has no .mrpack file.", "Esta versão não tem arquivo .mrpack.").to_string())?;
        log("normal", format!("{} {}", l.t("Downloading", "Baixando"), file.filename));
        pack = staging.0.join("pack.mrpack");
        if !client.download(file, &pack, cancel).await {
            return Err(match cancel.load(Ordering::Relaxed) {
                true => l.t("Cancelled.", "Cancelado."),
                false => l.t("Could not download the modpack.", "Não foi possível baixar o modpack."),
            }.into());
        }
    }
    let reader = BufReader::new(fs::File::open(&pack).map_err(io_error)?);
    let mut zip = ZipArchive::new(reader).map_err(|_| not_pack())?;
    let mut text = String::new();
    zip.by_name("modrinth.index.json").map_err(|_| not_pack())?.read_to_string(&mut text).map_err(|_| not_pack())?;
    let index: Index = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| not_pack())?;
    let title = index.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "modpack".into());
    log("normal", format!("{title} {}: {} {}", index.version_id, index.files.len(), l.t("files", "arquivos")));

    let in_prism = prism::is_instances_dir(&destination);
    let root = staging.0.join("out");
    let work = if in_prism { root.join(".minecraft") } else { root.clone() };
    fs::create_dir_all(&work).map_err(io_error)?;
    let mut report = Report { note: requirement(&index.dependencies), ..Default::default() };
    let mut jobs = Vec::new();
    for f in &index.files {
        let name = f.path.rsplit(['/', '\\']).next().unwrap_or(&f.path).to_string();
        if f.env.as_ref().is_some_and(|e| e.client == "unsupported") {
            report.skipped.push(name);
            continue;
        }
        let reason = match (safe_path(&f.path), f.downloads.iter().find(|u| u.starts_with(CDN)), f.hashes.contains_key("sha512")) {
            (None, _, _) => l.t("unsafe path in the pack, left out", "caminho inseguro no pacote, ficou de fora"),
            (_, None, _) => l.t("not hosted on Modrinth, not downloaded", "não está no Modrinth, não foi baixado"),
            (_, _, false) => l.t("no checksum in the pack, not downloaded", "sem checksum no pacote, não foi baixado"),
            (Some(rel), Some(url), true) => {
                let file = VersionFile { url: url.clone(), filename: name.clone(), primary: true, size: f.file_size, hashes: f.hashes.clone() };
                jobs.push((name, work.join(rel), file));
                continue;
            }
        };
        log("fail", format!("{name}: {reason}"));
        report.failed.push(Problem { name, reason: reason.into() });
    }

    let total = jobs.len();
    emit(Event::Progress { done: 0, total });
    let client = &client;
    let mut running = stream::iter(jobs.into_iter().map(|(name, dest, file)| async move {
        let ok = client.download(&file, &dest, cancel).await;
        (name, ok)
    }))
    .buffer_unordered(8);
    let mut done = 0;
    while let Some((name, ok)) = running.next().await {
        done += 1;
        emit(Event::Progress { done, total });
        if ok {
            log("ok", name.clone());
            report.success.push(name);
        } else if !cancel.load(Ordering::Relaxed) {
            let reason = l.t("download failed or checksum mismatch", "falha no download ou checksum diferente");
            log("fail", format!("{name}: {reason}"));
            report.failed.push(Problem { name, reason: reason.into() });
        }
    }
    drop(running);
    if cancel.load(Ordering::Relaxed) {
        report.cancelled = true;
        log("warn", l.t("Cancelled.", "Cancelado.").into());
        return Ok(report);
    }

    // Settings and extras the author put in the pack; client-overrides win.
    let copied = extract(&mut zip, "overrides/", &work).and_then(|n| Ok(n + extract(&mut zip, "client-overrides/", &work)?)).map_err(io_error)?;
    log("normal", format!("{copied} {}", l.t("files copied from the pack (settings and extras)", "arquivos copiados do pacote (configurações e extras)")));
    // Kept so the game page knows the Minecraft and loader versions.
    fs::write(work.join("modrinth.index.json"), &text).map_err(io_error)?;

    if in_prism {
        prism::write_instance(&root, &title, &index.dependencies).map_err(io_error)?;
        log("ok", l.t("Added to Prism as a new instance. If Prism is open and it does not show up, restart Prism.",
            "Adicionado ao Prism como uma nova instância. Se o Prism estiver aberto e ela não aparecer, reinicie o Prism.").into());
    }
    let out = unique_path(&destination, &sanitize(&title), "");
    fs::rename(&root, &out).map_err(io_error)?;
    report.output_path = out.display().to_string();
    log("ok", format!("{} {}", l.t("Installed in", "Instalado em"), report.output_path));
    if !report.note.is_empty() {
        log("normal", format!("{}: {}", l.t("Needs", "Precisa de"), report.note));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn paths() {
        assert!(safe_path("mods/sodium.jar").is_some());
        assert!(safe_path("config/a b/c.json").is_some());
        for bad in ["", "../x.jar", "mods/../../x", "/etc/x", "C:/x", "C:x", "\\\\server\\x", "mods/con.jar", "a:b", "mods/x. ", "./x"] {
            assert!(safe_path(bad).is_none(), "{bad}");
        }
    }

    #[tokio::test]
    async fn installs_a_local_pack() {
        let dir = std::env::temp_dir().join(format!("mrm-pack-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let index = r#"{"formatVersion":1,"game":"minecraft","versionId":"2.0","name":"Test: Pack","dependencies":{"minecraft":"1.21.1","fabric-loader":"0.16.9"},"files":[
            {"path":"mods/elsewhere.jar","hashes":{"sha512":"00"},"downloads":["https://example.com/a.jar"],"fileSize":1},
            {"path":"../evil.jar","hashes":{"sha512":"00"},"downloads":["https://cdn.modrinth.com/a.jar"],"fileSize":1},
            {"path":"mods/server.jar","hashes":{"sha512":"00"},"env":{"client":"unsupported","server":"required"},"downloads":["https://cdn.modrinth.com/b.jar"],"fileSize":1}
        ]}"#;
        let source = dir.join("test.mrpack");
        let mut zip = zip::ZipWriter::new(fs::File::create(&source).unwrap());
        for (name, data) in [("modrinth.index.json", index), ("overrides/config/a.txt", "pack"), ("client-overrides/config/a.txt", "client"), ("overrides/../escape.txt", "x"), ("overrides/options.txt", "o")] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(data.as_bytes()).unwrap();
        }
        zip.finish().unwrap();

        let out = dir.join("out");
        let report = install(source.to_str().unwrap(), out.to_str().unwrap(), Lang::En, &AtomicBool::new(false), &|_| {}).await.unwrap();
        let game = out.join("Test_ Pack");
        assert_eq!(report.output_path, game.display().to_string());
        assert_eq!(report.note, "Minecraft 1.21.1, Fabric Loader 0.16.9");
        assert_eq!(report.skipped, ["server.jar"]);
        let failed: Vec<&str> = report.failed.iter().map(|p| p.reason.as_str()).collect();
        assert_eq!(failed, ["not hosted on Modrinth, not downloaded", "unsafe path in the pack, left out"]);
        assert_eq!(fs::read_to_string(game.join("config/a.txt")).unwrap(), "client");
        assert!(game.join("options.txt").is_file() && game.join("modrinth.index.json").is_file());
        assert!(!out.join("escape.txt").exists() && !dir.join("escape.txt").exists() && !dir.join("evil.jar").exists());
        // Only the installed folder is left: the staging folder is gone.
        assert_eq!(fs::read_dir(&out).unwrap().count(), 1);

        // Into Prism's instances folder: a Prism instance whose game is in .minecraft.
        let instances = dir.join("prism").join("instances");
        fs::create_dir_all(&instances).unwrap();
        fs::write(dir.join("prism").join("prismlauncher.cfg"), "").unwrap();
        install(source.to_str().unwrap(), instances.to_str().unwrap(), Lang::En, &AtomicBool::new(false), &|_| {}).await.unwrap();
        let listed = prism::instances(&instances);
        assert_eq!(listed.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Test: Pack"]);
        let root = PathBuf::from(&listed[0].path);
        assert!(root.join(".minecraft/config/a.txt").is_file());
        let pack: serde_json::Value = serde_json::from_str(&fs::read_to_string(root.join("mmc-pack.json")).unwrap()).unwrap();
        let uids: Vec<&str> = pack["components"].as_array().unwrap().iter().map(|c| c["uid"].as_str().unwrap()).collect();
        assert_eq!(uids, ["net.minecraft", "net.fabricmc.intermediary", "net.fabricmc.fabric-loader"]);
        let d = crate::doctor::diagnose(&root, Lang::En).unwrap();
        assert_eq!((d.loader.as_str(), d.loader_version.as_str(), d.minecraft.as_str()), ("Fabric", "0.16.9", "1.21.1"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
