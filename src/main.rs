#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use modrinth_manager::{collection, doctor, game, loaders_for, pack, prism, Client, Event, Hit, Lang, Report, Version};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{Emitter, State};

/// One long job at a time (modpack install or collection download), which can be cancelled.
#[derive(Default)]
struct Running {
    busy: AtomicBool,
    cancel: AtomicBool,
}

impl Running {
    async fn run<'a, F>(&'a self, job: impl FnOnce(&'a AtomicBool) -> F) -> Result<Report, String>
    where
        F: std::future::Future<Output = Result<Report, String>> + 'a,
    {
        if self.busy.swap(true, Ordering::SeqCst) {
            return Err("busy".into());
        }
        self.cancel.store(false, Ordering::SeqCst);
        let result = job(&self.cancel).await;
        self.busy.store(false, Ordering::SeqCst);
        result
    }
}

fn emitter(app: tauri::AppHandle) -> impl Fn(Event) + Send + Sync {
    move |event| {
        let _ = app.emit("progress", event);
    }
}

#[tauri::command]
async fn tags() -> (Vec<String>, Vec<String>) {
    Client::new().tags().await
}

#[tauri::command]
async fn pick_folder(window: tauri::Window) -> Option<String> {
    rfd::AsyncFileDialog::new().set_parent(&window).pick_folder().await.map(|f| f.path().display().to_string())
}

#[tauri::command]
async fn pick_pack(window: tauri::Window) -> Option<String> {
    rfd::AsyncFileDialog::new().set_parent(&window).add_filter("Modrinth modpack", &["mrpack"]).pick_file().await
        .map(|f| f.path().display().to_string())
}

/// Opens a folder in the file manager.
#[tauri::command]
fn open_folder(path: String) {
    if Path::new(&path).is_dir() {
        #[cfg(windows)]
        let _ = std::process::Command::new("explorer").arg(&path).spawn();
    }
}

/// Prism's usual instances folder, when installed.
#[tauri::command]
fn prism_home() -> Option<String> {
    prism::home().map(|p| p.display().to_string())
}

#[tauri::command]
fn instances(dir: String) -> Vec<prism::Instance> {
    prism::instances(Path::new(&dir))
}

#[tauri::command]
fn is_prism(dir: String) -> bool {
    prism::is_instances_dir(Path::new(&dir))
}

#[tauri::command]
async fn search(query: String, mc: String, loader: String, lang: Lang) -> Result<Vec<Hit>, String> {
    Client::new().search(&query, "modpack", &mc, &loaders_for(&loader)).await
        .ok_or_else(|| lang.t("Could not reach Modrinth. Check your connection and try again.", "Não foi possível acessar o Modrinth. Confira a conexão e tente de novo.").into())
}

#[tauri::command]
async fn versions(project: String, lang: Lang) -> Result<Vec<Version>, String> {
    Client::new().versions(&project, "", &[]).await
        .ok_or_else(|| lang.t("Could not list the versions.", "Não foi possível listar as versões.").into())
}

#[tauri::command]
async fn install_pack(app: tauri::AppHandle, state: State<'_, Running>, source: String, destination: String, lang: Lang) -> Result<Report, String> {
    let emit = emitter(app);
    state.run(|cancel| pack::install(&source, &destination, lang, cancel, &emit)).await
}

#[tauri::command]
async fn items(collection: String, lang: Lang) -> Result<Vec<collection::Item>, String> {
    collection::items(&collection, lang).await
}

#[tauri::command]
async fn check(options: collection::Options) -> Result<Report, String> {
    collection::check(options).await
}

#[tauri::command]
async fn best(app: tauri::AppHandle, options: collection::Options) -> Result<collection::Coverage, String> {
    collection::coverage(options, &emitter(app)).await
}

#[tauri::command]
async fn download(app: tauri::AppHandle, state: State<'_, Running>, options: collection::Options) -> Result<Report, String> {
    let emit = emitter(app);
    state.run(|cancel| collection::run(options, cancel, &emit)).await
}

#[tauri::command]
fn cancel(state: State<'_, Running>) {
    state.cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
async fn diagnose(folder: String, lang: Lang) -> Result<doctor::Diagnosis, String> {
    // Reading hundreds of jars is disk work: keep it off the async threads.
    tauri::async_runtime::spawn_blocking(move || doctor::diagnose(Path::new(&folder), lang))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn fix(folder: String, fix: doctor::Fix, mc: String, loader: String, lang: Lang) -> Result<Report, String> {
    game::fix(Path::new(&folder), fix, &mc, &loader, lang).await
}

fn main() {
    tauri::Builder::default()
        .manage(Running::default())
        .invoke_handler(tauri::generate_handler![
            tags, pick_folder, pick_pack, open_folder, prism_home, instances, is_prism, search, versions, install_pack,
            items, check, best, download, cancel, diagnose, fix,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start the window");
}
