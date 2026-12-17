use super::{blocking, error, Cmd};
use aether::decoder::Track;
use serde_json::{json, Value};
use std::path::PathBuf;
use tauri::{plugin::{Builder, PluginHandle, TauriPlugin}, AppHandle, Manager, Wry};

pub(super) fn plugin() -> TauriPlugin<Wry> {
    Builder::new("aether")
        .setup(|app, api| {
            app.manage(api.register_android_plugin("audio.aether.player", "PlayerPlugin")?);
            Ok(())
        }).build()
}

fn call(app: &AppHandle, method: &'static str, args: Value) -> Cmd<Value> {
    app.state::<PluginHandle<Wry>>().run_mobile_plugin(method, args).map_err(error)
}

#[tauri::command]
pub async fn file_dialog(app: AppHandle, kind: String) -> Cmd<Vec<String>> {
    blocking(move || {
        let result = call(&app, "pick", json!({"kind":kind}))?;
        serde_json::from_value(result["paths"].clone()).map_err(error)
    }).await
}

pub(super) fn save(app: &AppHandle, path: PathBuf, name: String) -> Cmd<bool> {
    let result = call(app, "exportPlaylist", json!({"path":path,"name":name}));
    let _ = std::fs::remove_file(path);
    Ok(result?["saved"] == true)
}

pub(super) async fn sync_folders(app: AppHandle, roots: Vec<String>) -> Cmd<()> {
    blocking(move || call(&app,"syncFolders",json!({"roots":roots})).map(drop)).await
}

#[tauri::command]
pub async fn fullscreen(app: AppHandle, enabled: bool) -> Cmd<()> {
    blocking(move || call(&app, "fullscreen", json!({"enabled":enabled})).map(drop)).await
}

#[tauri::command]
pub async fn window_mode(app: AppHandle, mini: bool) -> Cmd<()> {
    blocking(move || call(&app, "compact", json!({"enabled":mini})).map(drop)).await
}

#[tauri::command]
pub fn top() {} // Android manages window stacking.

#[tauri::command]
pub async fn media_state(app: AppHandle, info: Option<Track>, playing: bool, running: bool, position: f64) -> Cmd<()> {
    blocking(move || call(&app,"playback",json!({
        "title":info.as_ref().map(|t| &t.title), "artist":info.as_ref().map(|t| &t.artist),
        "duration":info.as_ref().map(|t| t.duration), "playing":playing, "running":running, "position":position
    })).map(drop)).await
}
