//! Prism Launcher: list its instances, and turn an installed modpack into one.

use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
pub struct Instance {
    pub name: String,
    pub path: String,
}

/// The instances folder of Prism installed the usual way. Portable installs: choose it by hand.
pub fn home() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("APPDATA")?).join("PrismLauncher").join("instances");
    dir.is_dir().then_some(dir)
}

/// Prism's instances folder: the folder next to prismlauncher.cfg.
pub fn is_instances_dir(dir: &Path) -> bool {
    dir.parent().is_some_and(|p| p.join("prismlauncher.cfg").is_file())
}

pub fn instances(dir: &Path) -> Vec<Instance> {
    let mut list: Vec<Instance> = fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let cfg = fs::read_to_string(e.path().join("instance.cfg")).ok()?;
        let name = cfg.lines().find_map(|l| l.strip_prefix("name=")).map(str::trim).filter(|n| !n.is_empty())
            .map_or_else(|| e.file_name().to_string_lossy().into_owned(), String::from);
        Some(Instance { name, path: e.path().display().to_string() })
    }).collect();
    list.sort_by_key(|i| i.name.to_lowercase());
    list
}

/// Writes instance.cfg and mmc-pack.json, so Prism lists `root` (game in root/.minecraft)
/// as an instance. `deps` are the modpack's: "minecraft", "fabric-loader", "neoforge", ...
pub fn write_instance(root: &Path, name: &str, deps: &HashMap<String, String>) -> std::io::Result<()> {
    let mut components = Vec::new();
    if let Some(mc) = deps.get("minecraft") {
        components.push(json!({ "uid": "net.minecraft", "version": mc, "important": true }));
        // Fabric and Quilt run on Intermediary mappings, versioned like Minecraft.
        if deps.contains_key("fabric-loader") || deps.contains_key("quilt-loader") {
            components.push(json!({ "uid": "net.fabricmc.intermediary", "version": mc, "dependencyOnly": true }));
        }
    }
    for (key, uid) in [("fabric-loader", "net.fabricmc.fabric-loader"), ("quilt-loader", "org.quiltmc.quilt-loader"), ("neoforge", "net.neoforged"), ("forge", "net.minecraftforge")] {
        if let Some(v) = deps.get(key) {
            components.push(json!({ "uid": uid, "version": v }));
        }
    }
    let pack = json!({ "components": components, "formatVersion": 1 });
    fs::write(root.join("mmc-pack.json"), serde_json::to_string_pretty(&pack)?)?;
    let name = name.replace(['\r', '\n'], " ");
    fs::write(root.join("instance.cfg"), format!("[General]\nConfigVersion=1.2\nInstanceType=OneSix\nname={name}\niconKey=default\n"))
}
