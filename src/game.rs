//! Applies the crash check's fixes to a game folder: install a missing mod, update a
//! mod to the version that fits, or turn a jar off/on the way Prism does (.disabled).
//! Acts only when asked. Files are renamed or moved to mods-backup, never deleted.

use crate::doctor::{self, Fix};
use crate::{free_path, loaders_for, newest, sanitize, sha512_file, Client, Lang, Problem, Report, VersionFile};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

fn offline(l: Lang) -> String {
    l.t("Could not reach Modrinth. Check your connection and try again.", "Não foi possível acessar o Modrinth. Confira a conexão e tente de novo.").into()
}

fn io_error(l: Lang) -> impl Fn(std::io::Error) -> String {
    move |e| format!("{}: {e}", l.t("Could not change the files", "Não foi possível alterar os arquivos"))
}

fn need_target(mc: &str, loader: &str, l: Lang) -> Result<(), String> {
    match mc.trim().is_empty() || loader.trim().is_empty() {
        true => Err(l.t("Set the Minecraft version and loader of this game first.", "Informe antes a versão do Minecraft e o loader deste jogo.").into()),
        false => Ok(()),
    }
}

/// The game folder and its mods folder (which may not exist yet).
fn folders(folder: &Path, l: Lang) -> Result<(PathBuf, PathBuf), String> {
    let (game, mods) = doctor::locate(folder).ok_or_else(|| doctor::no_game(l))?;
    let mods = mods.unwrap_or_else(|| game.join("mods"));
    Ok((game, mods))
}

/// (file, SHA-512) of the enabled jars, or of the named files. Disk work: run it off the async threads.
async fn hashed(mods: PathBuf, only: Option<Vec<String>>) -> Vec<(String, String)> {
    tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        for entry in fs::read_dir(&mods).into_iter().flatten().flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            let wanted = match &only {
                Some(list) => list.contains(&file),
                None => file.to_lowercase().ends_with(".jar"),
            };
            if let Some(hash) = wanted.then(|| sha512_file(&entry.path())).flatten() {
                out.push((file, hash));
            }
        }
        out.sort();
        out
    })
    .await
    .unwrap_or_default()
}

/// Renames x.jar to x.jar.disabled or back. Returns the new file name.
pub fn set_enabled(folder: &Path, file: &str, enabled: bool, l: Lang) -> Result<String, String> {
    let (_, mods) = folders(folder, l)?;
    // The name comes from the window: only a plain jar directly inside the mods folder.
    let low = file.to_lowercase();
    let plain = Path::new(file).file_name().is_some_and(|n| n == file) && sanitize(file) == file;
    if !plain || !(low.ends_with(".jar") || low.ends_with(".jar.disabled")) || !mods.join(file).is_file() {
        return Err(format!("{file}: {}", l.t("not found in the mods folder", "não encontrado na pasta mods")));
    }
    let name = match (enabled, file.strip_suffix(".disabled")) {
        (true, Some(jar)) => jar.to_string(),
        (false, None) => format!("{file}.disabled"),
        _ => return Ok(file.into()),
    };
    if mods.join(&name).exists() {
        return Err(format!("{name}: {}", l.t("a file with this name already exists", "já existe um arquivo com esse nome")));
    }
    fs::rename(mods.join(file), mods.join(&name)).map_err(io_error(l))?;
    Ok(name)
}

/// Moves the old jar to mods-backup, then downloads the new one; puts the old one back if that fails.
async fn replace(client: &Client, game: &Path, mods: &Path, file: &str, new: &VersionFile, l: Lang) -> Result<String, String> {
    let backup = game.join("mods-backup");
    fs::create_dir_all(&backup).map_err(io_error(l))?;
    let (old, kept) = (mods.join(file), free_path(&backup, file));
    fs::rename(&old, &kept).map_err(io_error(l))?;
    let dest = free_path(mods, &sanitize(&new.filename));
    if client.download(new, &dest, &AtomicBool::new(false)).await {
        Ok(dest.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()))
    } else {
        let _ = fs::rename(&kept, &old);
        Err(l.t("download failed or checksum mismatch", "falha no download ou checksum diferente").into())
    }
}

/// Replaces the named jars with their newest version for this game.
pub async fn update(folder: &Path, files: Vec<String>, mc: &str, loader: &str, l: Lang) -> Result<Report, String> {
    let (game, mods) = folders(folder, l)?;
    need_target(mc, loader, l)?;
    let client = Client::new();
    let list = hashed(mods.clone(), Some(files)).await;
    let hashes: Vec<String> = list.iter().map(|(_, h)| h.clone()).collect();
    let latest = client.latest_for(&hashes, mc.trim(), &loaders_for(loader)).await.ok_or_else(|| offline(l))?;
    let mut report = Report::default();
    for (file, hash) in list {
        let Some((version, new)) = latest.get(&hash).and_then(|v| Some((v, v.primary()?))) else {
            let reason = format!("{} Minecraft {mc} / {loader}", l.t("not from Modrinth, or no version for", "não é do Modrinth, ou não tem versão para"));
            report.incompatible.push(Problem { name: file, reason });
            continue;
        };
        if new.hashes.get("sha512") == Some(&hash) {
            report.skipped.push(file);
            continue;
        }
        match replace(&client, &game, &mods, &file, new, l).await {
            Ok(name) => report.success.push(format!("{file} -> {name} ({})", version.version_number)),
            Err(reason) => report.failed.push(Problem { name: file, reason }),
        }
    }
    Ok(report)
}

/// Installs a Modrinth project and the mods it requires that are not installed yet. Its
/// file must contain the mod ID `expect`, or it is removed again and nothing is
/// installed: a project found by name may not be the mod asked for.
async fn install(folder: &Path, project: &str, mc: &str, loader: &str, expect: &str, l: Lang) -> Result<Report, String> {
    let (_, mods) = folders(folder, l)?;
    need_target(mc, loader, l)?;
    let mc = mc.trim();
    fs::create_dir_all(&mods).map_err(io_error(l))?;
    let client = Client::new();
    let hashes: Vec<String> = hashed(mods.clone(), None).await.into_iter().map(|(_, h)| h).collect();
    let mut installed: HashSet<String> = client.identify(&hashes).await.ok_or_else(|| offline(l))?
        .into_values().map(|v| v.project_id).collect();
    let loaders = loaders_for(loader);
    let mut report = Report::default();
    let mut queue = vec![project.to_string()];
    let mut first = true;
    while let Some(id) = queue.pop() {
        let top = std::mem::replace(&mut first, false);
        let Some(p) = client.project(&id).await else {
            report.failed.push(Problem { name: id, reason: l.t("not found on Modrinth", "não encontrado no Modrinth").into() });
            continue;
        };
        let name = p.name();
        if !installed.insert(p.id.clone()) {
            report.skipped.push(name);
            continue;
        }
        let versions = client.versions(&p.id, mc, &loaders).await.unwrap_or_default();
        let Some((version, file)) = newest(versions.iter(), true).and_then(|v| Some((v, v.primary()?))) else {
            report.incompatible.push(Problem { name, reason: format!("{} Minecraft {mc} / {loader}", l.t("no version for", "sem versão para")) });
            continue;
        };
        let dest = free_path(&mods, &sanitize(&file.filename));
        if !client.download(file, &dest, &AtomicBool::new(false)).await {
            report.failed.push(Problem { name, reason: l.t("download failed or checksum mismatch", "falha no download ou checksum diferente").into() });
            continue;
        }
        if top && !doctor::mod_ids(&dest).iter().any(|i| i == expect) {
            let _ = fs::remove_file(&dest);
            return Ok(Report::default());
        }
        report.success.push(format!("{name} {}", version.version_number));
        queue.extend(version.dependencies.iter()
            .filter(|d| d.dependency_type == "required")
            .filter_map(|d| d.project_id.clone())
            .filter(|d| !installed.contains(d)));
    }
    Ok(report)
}

/// Applies one fix from the crash check.
pub async fn fix(folder: &Path, fix: Fix, mc: &str, loader: &str, l: Lang) -> Result<Report, String> {
    match fix {
        Fix::Disable { file } => {
            set_enabled(folder, &file, false, l)?;
            Ok(Report { success: vec![file], ..Default::default() })
        }
        Fix::Enable { file } => {
            let name = set_enabled(folder, &file, true, l)?;
            Ok(Report { success: vec![name], ..Default::default() })
        }
        Fix::Update { file } => update(folder, vec![file], mc, loader, l).await,
        Fix::Install { id } => {
            need_target(mc, loader, l)?;
            // Mod IDs often match the Modrinth slug; otherwise try the top search results.
            let hits = Client::new().search(&id, "mod", mc.trim(), &loaders_for(loader)).await.unwrap_or_default();
            let mut tried = HashSet::new();
            let candidates = [id.clone(), id.replace('_', "-")].into_iter().chain(hits.into_iter().take(3).map(|h| h.id));
            for candidate in candidates {
                if !tried.insert(candidate.clone()) {
                    continue;
                }
                let report = install(folder, &candidate, mc, loader, &id, l).await?;
                if !report.success.is_empty() {
                    return Ok(report);
                }
            }
            Err(format!("\"{id}\": {}", l.t(
                "no matching mod found on Modrinth for this game. Look for it on its author's page.",
                "nenhum mod correspondente no Modrinth para este jogo. Procure na página do autor.",
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggles_only_jars_in_the_mods_folder() {
        let game = std::env::temp_dir().join(format!("mrm-game-{}", std::process::id()));
        let _ = fs::remove_dir_all(&game);
        fs::create_dir_all(game.join("mods")).unwrap();
        fs::write(game.join("mods/a.jar"), "x").unwrap();
        fs::write(game.join("options.txt"), "x").unwrap();
        assert_eq!(set_enabled(&game, "a.jar", false, Lang::En).unwrap(), "a.jar.disabled");
        assert!(game.join("mods/a.jar.disabled").is_file());
        assert_eq!(set_enabled(&game, "a.jar.disabled", true, Lang::En).unwrap(), "a.jar");
        fs::write(game.join("mods/a.jar.disabled"), "y").unwrap();
        assert!(set_enabled(&game, "a.jar", false, Lang::En).is_err(), "never overwrites");
        for bad in ["../options.txt", "..", "options.txt", "sub/a.jar", "missing.jar"] {
            assert!(set_enabled(&game, bad, false, Lang::En).is_err(), "{bad}");
        }
        assert!(game.join("options.txt").is_file());
        fs::remove_dir_all(&game).unwrap();
    }

    /// Real network: run with `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn live_fixes() {
        let game = std::env::temp_dir().join(format!("mrm-live-{}", std::process::id()));
        let _ = fs::remove_dir_all(&game);
        fs::create_dir_all(game.join("mods")).unwrap();
        let (mc, loader) = ("1.21.1", "fabric");
        let install = |id: &str| fix(&game, Fix::Install { id: id.into() }, mc, loader, Lang::En);
        // Mod Menu requires Fabric API (and more), which come with it.
        let r = install("modmenu").await.unwrap();
        assert!(r.success[0].starts_with("Mod Menu") && r.success.iter().any(|s| s.starts_with("Fabric API")) && r.failed.is_empty(),
            "{:?} {:?}", r.success, r.failed.iter().map(|p| &p.reason).collect::<Vec<_>>());
        // A mod ID that is not the slug: found through search, checked against the jar.
        let r = install("cloth_config").await;
        assert!(r.is_err() || r.as_ref().unwrap().success.iter().any(|s| s.contains("Cloth")), "{:?}", r.map(|r| r.success));
        assert!(install("no_such_mod_xyz_123").await.is_err());

        // An older Sodium is replaced; the old jar goes to mods-backup.
        let client = Client::new();
        let versions = client.versions("sodium", mc, &loaders_for(loader)).await.unwrap();
        let old = versions.last().unwrap().primary().unwrap().clone();
        assert!(client.download(&old, &game.join("mods").join(&old.filename), &AtomicBool::new(false)).await);
        let r = fix(&game, Fix::Update { file: old.filename.clone() }, mc, loader, Lang::En).await.unwrap();
        assert_eq!(r.success.len(), 1, "{:?}", r.failed.iter().map(|p| &p.reason).collect::<Vec<_>>());
        assert!(game.join("mods-backup").join(&old.filename).is_file());

        // Fabric API turned off in the launcher, with a mod that needs it: the check offers to turn it back on.
        let mut jar = zip::ZipWriter::new(fs::File::create(game.join("mods/needs-api.jar")).unwrap());
        jar.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut jar, br#"{"id":"needs_api","version":"1","depends":{"fabric-api":"*"}}"#).unwrap();
        jar.finish().unwrap();
        let api = fs::read_dir(game.join("mods")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned())
            .find(|n| n.starts_with("fabric-api")).unwrap();
        fix(&game, Fix::Disable { file: api.clone() }, mc, loader, Lang::En).await.unwrap();
        let d = doctor::diagnose(&game, Lang::En).unwrap();
        let wanted = Fix::Enable { file: format!("{api}.disabled") };
        let finding = d.problems.iter().find(|f| f.fixes.contains(&wanted))
            .unwrap_or_else(|| panic!("{:#?}", d.problems.iter().map(|f| (&f.text, &f.fixes)).collect::<Vec<_>>()));
        assert!(finding.auto, "{}", finding.text);
        fix(&game, wanted, mc, loader, Lang::En).await.unwrap();
        let d = doctor::diagnose(&game, Lang::En).unwrap();
        assert!(d.problems.iter().all(|f| f.level != "error"), "{:?}", d.problems.iter().map(|f| &f.text).collect::<Vec<_>>());
        fs::remove_dir_all(&game).unwrap();
    }
}
