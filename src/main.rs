#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use modrinth_collection_downloader::{self as core, Client, Event, Item, Lang, Options, Report};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{Emitter, State};

#[derive(Default)]
struct Running {
    busy: AtomicBool,
    cancel: AtomicBool,
}

#[tauri::command]
async fn items(collection: String, lang: Lang) -> Result<Vec<Item>, String> {
    Client::new().items(&collection, lang).await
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
async fn check(options: Options) -> Result<Report, String> {
    core::check(options).await
}

#[tauri::command]
async fn download(app: tauri::AppHandle, state: State<'_, Running>, options: Options) -> Result<Report, String> {
    if state.busy.swap(true, Ordering::SeqCst) {
        return Err("busy".into());
    }
    state.cancel.store(false, Ordering::SeqCst);
    let emit = move |event: Event| {
        let _ = app.emit("progress", event);
    };
    let result = core::run(options, &state.cancel, &emit).await;
    state.busy.store(false, Ordering::SeqCst);
    result
}

#[tauri::command]
async fn diagnose(folder: String, lang: Lang) -> Result<core::doctor::Diagnosis, String> {
    // Reading hundreds of jars is disk work: keep it off the async threads.
    tauri::async_runtime::spawn_blocking(move || core::doctor::diagnose(std::path::Path::new(&folder), lang))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn cancel(state: State<'_, Running>) {
    state.cancel.store(true, Ordering::SeqCst);
}

fn main() {
    tauri::Builder::default()
        .manage(Running::default())
        .invoke_handler(tauri::generate_handler![items, tags, pick_folder, check, download, cancel, diagnose])
        .run(tauri::generate_context!())
        .expect("failed to start the window");
}
