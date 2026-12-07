#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use modrinth_collection_downloader::{self as core, Client, Event, Item, Lang, Options, Report};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{Emitter, State};

#[derive(Default)]
struct Running {
    busy: AtomicBool,
    cancel: Arc<AtomicBool>,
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
async fn pick_folder() -> Option<String> {
    rfd::AsyncFileDialog::new().pick_folder().await.map(|f| f.path().display().to_string())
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
fn cancel(state: State<'_, Running>) {
    state.cancel.store(true, Ordering::SeqCst);
}

fn main() {
    tauri::Builder::default()
        .manage(Running::default())
        .invoke_handler(tauri::generate_handler![items, tags, pick_folder, download, cancel])
        .run(tauri::generate_context!())
        .expect("failed to start the window");
}
