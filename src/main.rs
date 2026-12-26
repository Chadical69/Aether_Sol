#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(target_os = "android"))]
mod media;
#[cfg(target_os = "android")]
#[path = "android.rs"]
mod media;
#[cfg(target_os = "android")]
use media::*;

use aether::{audio::{self, Engine}, database::{self, Group, Search, Tags}, decoder::{executable, Decoder, Track}, dsp::Effects, library, lyrics, metadata, playlist};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use std::{path::{Path, PathBuf}, sync::{mpsc::Sender, Mutex}};
use tauri::{Emitter, Manager, State};
#[cfg(not(target_os = "android"))]
use tauri::{DragDropEvent, WebviewEvent};

struct App {
    db: Mutex<Connection>,
    db_path: PathBuf,
    decoder: Decoder,
    scan: Sender<library::Request>,
    engine: Engine,
    files: Mutex<Vec<String>>,
}

type Cmd<T> = Result<T, String>;
fn error(e: impl std::fmt::Display) -> String { e.to_string() }

// Scanner details can contain personal paths. Only persist static status messages.
fn diagnostic(path: &Path, message: &'static str) {
    use std::{fs::OpenOptions, io::Write, time::{SystemTime, UNIX_EPOCH}};
    if path.metadata().is_ok_and(|meta| meta.len() > 512_000) {
        let previous = path.with_extension("previous.log");
        let _ = std::fs::remove_file(&previous);
        let _ = std::fs::rename(path,previous);
    }
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let message = message.replace(['\r','\n'], " ");
        let _ = writeln!(file,"{seconds} {message}");
    }
}

#[test]
fn scanner_database_error_logs_only_the_status() {
    let temp = tempfile::tempdir().unwrap();
    let log = temp.path().join("aether.log");
    let db = temp.path().join("private-folder").join("missing.db");
    let (tx, rx) = std::sync::mpsc::channel();
    let _scan = library::start_with_status(db, Decoder::at(temp.path()), move |detail, status| {
        diagnostic(&log,status);
        tx.send(detail).unwrap();
    });
    let detail = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    assert!(!detail.is_empty());
    let entry = std::fs::read_to_string(temp.path().join("aether.log")).unwrap();
    assert_eq!(entry.trim().split_once(' ').unwrap().1,"Scanner database unavailable");
}

fn codec_dir(resource: &Path) -> PathBuf {
    let bundled = resource.join("codec");
    if bundled.join(executable("ffmpeg")).is_file() { return bundled; }
    #[cfg(target_os="linux")]
    if let Some(appdir) = std::env::var_os("APPDIR") {
        for name in ["Aether","aether"] {
            let dir = Path::new(&appdir).join("usr").join("lib").join(name).join("codec");
            if dir.join(executable("ffmpeg")).is_file() { return dir; }
        }
    }
    #[cfg(target_os="macos")]
    if let Ok(path) = std::env::current_exe() {
        if let Some(contents) = path.parent().and_then(Path::parent) {
            let dir = contents.join("Resources").join("codec");
            if dir.join("ffmpeg").is_file() { return dir; }
        }
    }
    std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.join("codec"))).unwrap_or(bundled)
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Cmd<T> + Send + 'static) -> Cmd<T> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(error)?
}

#[derive(Serialize)]
struct Init { roots: Vec<String>, prefs: Value, session: Value, playlists: Vec<playlist::Playlist>, favorites: Vec<i64>, files: Vec<String>, version: String }

#[tauri::command]
fn init(app: State<App>) -> Cmd<Init> {
    let conn = app.db.lock().map_err(error)?;
    let mut st = conn.prepare("SELECT id FROM favorites").map_err(error)?;
    let favorites = st.query_map([], |r| r.get(0)).map_err(error)?.collect::<rusqlite::Result<Vec<_>>>().map_err(error)?;
    Ok(Init { roots:library::roots(&conn).map_err(error)?, prefs:database::setting(&conn,"preferences").map_err(error)?,
        session:database::session(&conn).map_err(error)?, playlists:playlist::list(&conn).map_err(error)?,
        favorites, files:std::mem::take(&mut *app.files.lock().map_err(error)?), version:env!("CARGO_PKG_VERSION").into() })
}

#[tauri::command]
fn pending_files(app: State<App>) -> Cmd<Vec<String>> { Ok(std::mem::take(&mut *app.files.lock().map_err(error)?)) }

#[tauri::command]
fn frontend_ready(app: tauri::AppHandle) {
    if std::env::var_os("AETHER_UI_SMOKE_DIR").is_some() { app.exit(0); }
}

#[tauri::command]
fn settings(app: State<App>, key: String, value: Value) -> Cmd<()> {
    if key == "session" { return database::save_session(&mut *app.db.lock().map_err(error)?,&value).map_err(error); }
    if key != "preferences" { return Err("Unknown setting".into()); }
    database::put_setting(&*app.db.lock().map_err(error)?,&key,&value).map_err(error)
}

#[tauri::command]
async fn browse(app: State<'_, App>, view: String, filter: String, text: String, sort: String, offset: u32, preview: Option<bool>) -> Cmd<Search> {
    let db = app.db_path.clone();
    blocking(move || {
        let db = database::connect(&db).map_err(error)?;
        if view == "playlist" { return playlist::tracks(&db,filter.parse().map_err(error)?,&text,offset).map_err(error); }
        database::page(&db,&view,&filter,&text,&sort,offset,preview.unwrap_or(false)).map_err(error)
    }).await
}

#[tauri::command]
async fn groups(app: State<'_, App>, view: String, limit: u32, offset: u32) -> Cmd<Vec<Group>> {
    let db = app.db_path.clone();
    blocking(move || database::groups(&database::connect(&db).map_err(error)?,&view,limit,offset).map_err(error)).await
}

#[tauri::command]
async fn track_ids(app: State<'_, App>, view: String, filter: String, text: String, sort: String) -> Cmd<Vec<i64>> {
    let db = app.db_path.clone();
    blocking(move || {
        let conn = database::connect(&db).map_err(error)?;
        if view == "playlist" { return playlist::ids(&conn,filter.parse().map_err(error)?).map_err(error); }
        database::ids(&conn,&view,&filter,&text,&sort).map_err(error)
    }).await
}

#[tauri::command]
fn playlist_order(app: State<App>, id: i64, from: usize, to: Option<usize>) -> Cmd<()> {
    playlist::move_or_remove(&mut *app.db.lock().map_err(error)?,id,from,to).map_err(error)
}

#[tauri::command]
fn get_track(app: State<App>, id: i64) -> Cmd<Track> { database::track(&*app.db.lock().map_err(error)?,id).map_err(error) }

#[tauri::command]
fn get_tracks(app: State<App>, ids: Vec<i64>) -> Cmd<Vec<Track>> {
    database::queue_tracks(&*app.db.lock().map_err(error)?,&ids).map_err(error)
}

#[tauri::command]
async fn art(app: State<'_, App>, id: i64) -> Cmd<Option<String>> {
    let decoder = app.decoder.clone();
    let db = app.db_path.clone();
    blocking(move || {
        let conn = database::connect(&db).map_err(error)?;
        let bytes = match database::artwork_override(&conn,id).map_err(error)? {
            Some(bytes) => bytes,
            None => decoder.artwork(&database::track(&conn,id).map_err(error)?)?,
        };
        let Some(kind) = image_kind(&bytes) else { return Ok(None); };
        let mut url = String::with_capacity(24 + bytes.len().div_ceil(3) * 4);
        url.push_str(&format!("data:image/{kind};base64,"));
        STANDARD.encode_string(bytes,&mut url);
        Ok(Some(url))
    }).await
}

fn image_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\xff\xd8\xff") { Some("jpeg") }
    else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") { Some("png") }
    else { None }
}

#[tauri::command]
async fn set_artwork(app: State<'_, App>, id: i64, path: Option<String>) -> Cmd<()> {
    let db = app.db_path.clone();
    let decoder = app.decoder.clone();
    blocking(move || {
        let converted = if let Some(path) = path {
            let path = Path::new(&path);
            let meta = path.metadata().map_err(error)?;
            if !meta.is_file() || meta.len() > 16_000_000 {
                return Err("Choose a JPG or PNG image under 16 MB".into());
            }
            use std::io::Read;
            let mut header = [0; 8];
            std::fs::File::open(path).and_then(|mut file| file.read_exact(&mut header)).map_err(error)?;
            if image_kind(&header).is_none() { return Err("Choose a JPG or PNG image".into()); }
            let bytes = decoder.decode_cover(path)?;
            if bytes.is_empty() { return Err("The selected image could not be decoded".into()); }
            Some(bytes)
        } else {
            None
        };
        let conn = database::connect(&db).map_err(error)?;
        database::set_artwork_override(&conn,id,converted.as_deref()).map_err(error)
    }).await
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
async fn file_dialog(kind: String) -> Cmd<Vec<String>> {
    blocking(move || {
        let dialog = rfd::FileDialog::new();
        let paths = match kind.as_str() {
            "folders" => dialog.pick_folders(),
            "playlist" => dialog.add_filter("M3U playlist", &["m3u","m3u8"]).pick_files(),
            "artwork" => dialog.add_filter("Artwork image", &["jpg","jpeg","png"]).pick_files(),
            "audio" => dialog.pick_files(),
            _ => return Err("Unknown file dialog".into()),
        };
        Ok(paths.unwrap_or_default().into_iter().filter_map(|p| p.into_os_string().into_string().ok()).collect())
    }).await
}

#[tauri::command]
fn add_root(app: State<App>, path: String) -> Cmd<Vec<String>> {
    if !Path::new(&path).is_absolute() || !Path::new(&path).is_dir() { return Err("Select an accessible music folder".into()); }
    let conn = app.db.lock().map_err(error)?;
    let roots = library::roots(&conn).map_err(error)?;
    if roots.iter().any(|old| Path::new(old).starts_with(&path) || Path::new(&path).starts_with(old)) {
        if roots.contains(&path) { return Ok(roots); }
        return Err("This folder overlaps a music folder already in the library".into());
    }
    conn.execute("INSERT INTO roots VALUES(?)",[&path]).map_err(error)?;
    app.scan.send(library::Request::Refresh(Some(path))).map_err(error)?;
    library::roots(&conn).map_err(error)
}

#[tauri::command]
fn remove_root(app: State<App>, path: String) -> Cmd<Vec<String>> {
    let mut conn = app.db.lock().map_err(error)?;
    let tx = conn.transaction().map_err(error)?;
    tx.execute("DELETE FROM tracks WHERE root=?",[&path]).map_err(error)?;
    tx.execute("DELETE FROM roots WHERE path=?",[&path]).map_err(error)?;
    tx.commit().map_err(error)?;
    let _ = app.scan.send(library::Request::Changed(Vec::new()));
    library::roots(&conn).map_err(error)
}

#[tauri::command]
async fn refresh(handle: tauri::AppHandle, app: State<'_, App>) -> Cmd<()> {
    #[cfg(target_os = "android")]
    {
        let roots = library::roots(&*app.db.lock().map_err(error)?).map_err(error)?;
        media::sync_folders(handle, roots).await?;
    }
    #[cfg(not(target_os = "android"))]
    let _ = handle;
    app.scan.send(library::Request::Refresh(None)).map_err(error)
}

#[derive(Serialize)]
struct Imported { ids: Vec<i64>, failures: Vec<String> }

#[tauri::command]
async fn import_files(app: State<'_, App>, paths: Vec<String>) -> Cmd<Imported> {
    let db = app.db_path.clone();
    let decoder = app.decoder.clone();
    blocking(move || {
        let conn = database::connect(&db).map_err(error)?;
        let mut result = Imported { ids:Vec::new(),failures:Vec::new() };
        for path in paths {
            let file = Path::new(&path);
            if !file.is_file() { result.failures.push(format!("Unavailable file: {path}")); continue; }
            match library::import(&conn,&decoder,file,"") { Ok(id) => result.ids.push(id), Err(e) => result.failures.push(e.to_string()) }
        }
        Ok(result)
    }).await
}

#[tauri::command]
fn favorite(app: State<App>, id: i64, value: bool) -> Cmd<()> {
    let conn = app.db.lock().map_err(error)?;
    conn.execute(if value {"INSERT OR IGNORE INTO favorites VALUES(?)"} else {"DELETE FROM favorites WHERE id=?"},[id]).map_err(error)?;
    Ok(())
}

#[tauri::command]
fn record(app: State<App>, id: i64) -> Cmd<()> {
    app.db.lock().map_err(error)?.execute("INSERT INTO history VALUES(?,unixepoch()) ON CONFLICT(id) DO UPDATE SET played=excluded.played",[id]).map_err(error)?;
    Ok(())
}

#[tauri::command]
fn update_tags(app: State<App>, id: i64, tags: Tags) -> Cmd<Track> {
    let mut conn = app.db.lock().map_err(error)?;
    database::edit(&mut conn,id,tags).map_err(error)?;
    database::track(&conn,id).map_err(error)
}

fn metadata_enabled(conn: &Connection) -> Cmd<()> {
    let prefs = database::setting(conn,"preferences").map_err(error)?;
    if prefs["metadata"] != "musicbrainz" { return Err("Enable MusicBrainz in Settings to look up metadata".into()); }
    Ok(())
}

#[test]
fn musicbrainz_requires_explicit_opt_in() {
    let conn = database::open(Path::new(":memory:")).unwrap();
    assert!(metadata_enabled(&conn).is_err());
    for mode in ["off", "musicbrainz", "off"] {
        database::put_setting(&conn,"preferences",&serde_json::json!({"metadata":mode})).unwrap();
        assert_eq!(metadata_enabled(&conn).is_ok(),mode == "musicbrainz");
    }
}

#[tauri::command]
async fn find_metadata(app: State<'_, App>, id: i64) -> Cmd<Vec<metadata::Match>> {
    let db = app.db_path.clone();
    blocking(move || {
        let conn = database::connect(&db).map_err(error)?;
        metadata_enabled(&conn)?;
        let track = database::track(&conn,id).map_err(error)?;
        drop(conn);
        metadata::search(&track)
    }).await
}

#[tauri::command]
async fn apply_metadata(app: State<'_, App>, id: i64, tags: Tags, release: Option<String>) -> Cmd<Track> {
    let db = app.db_path.clone();
    blocking(move || {
        let mut conn = database::connect(&db).map_err(error)?;
        metadata_enabled(&conn)?;
        let cover = release.as_deref().map(metadata::cover).transpose()?;
        if cover.as_deref().is_some_and(|bytes| image_kind(bytes).is_none()) {
            return Err("The cover service returned an unsupported image".into());
        }
        database::edit_with_artwork(&mut conn,id,tags,cover.as_deref()).map_err(error)?;
        database::track(&conn,id).map_err(error)
    }).await
}

#[tauri::command]
async fn autoeq_file(path: Option<[String; 3]>) -> Cmd<String> {
    blocking(move || metadata::autoeq_file(path)).await
}

#[tauri::command]
async fn find_lyrics(app: State<'_, App>, id: i64) -> Cmd<Vec<metadata::LyricMatch>> {
    let db = app.db_path.clone();
    blocking(move || {
        let track = database::track(&database::connect(&db).map_err(error)?,id).map_err(error)?;
        metadata::find_lyrics(&track)
    }).await
}

#[tauri::command]
async fn get_lyrics(app: State<'_, App>, id: i64) -> Cmd<String> {
    let db = app.db_path.clone();
    let decoder = app.decoder.clone();
    blocking(move || {
        let conn = database::connect(&db).map_err(error)?;
        let track = database::track(&conn,id).map_err(error)?;
        lyrics::read(&conn,&decoder,&track).map_err(error)
    }).await
}

#[tauri::command]
fn save_lyrics(app: State<App>, id: i64, text: String) -> Cmd<()> {
    if text.len() > 500_000 { return Err("Lyrics are limited to 500 KB".into()); }
    lyrics::save(&*app.db.lock().map_err(error)?,id,&text).map_err(error)
}

#[tauri::command]
fn playlists(app: State<App>) -> Cmd<Vec<playlist::Playlist>> { playlist::list(&*app.db.lock().map_err(error)?).map_err(error) }

#[tauri::command]
fn playlist_action(app: State<App>, action: String, id: Option<i64>, name: Option<String>, rule: Option<String>, tracks: Option<Vec<i64>>) -> Cmd<i64> {
    let mut conn = app.db.lock().map_err(error)?;
    if action == "create" { return playlist::create(&conn,name.as_deref().unwrap_or(""),rule.as_deref()).map_err(error); }
    let id = id.ok_or("Select a playlist")?;
    match action.as_str() {
        "rename" => {
            let name = name.as_deref().unwrap_or("").trim();
            if name.is_empty() { return Err("Enter a playlist name".into()); }
            conn.execute("UPDATE playlists SET name=? WHERE id=?",params![name,id]).map_err(error)?;
        }
        "delete" => { conn.execute("DELETE FROM playlists WHERE id=?",[id]).map_err(error)?; }
        action @ ("replace" | "append") => {
            let ids = tracks.ok_or("Select a track")?;
            let editable = conn.query_row("SELECT rule IS NULL FROM playlists WHERE id=?",[id],|r| r.get::<_,bool>(0)).map_err(error)?;
            if !editable { return Err("Smart playlists are populated by their search rule".into()); }
            if action == "replace" { playlist::replace(&mut conn,id,&ids).map_err(error)?; }
            else { for track in ids { playlist::append(&conn,id,track).map_err(error)?; } }
        }
        _ => return Err("Unknown playlist action".into()),
    }
    Ok(id)
}

#[tauri::command]
async fn import_playlist(app: State<'_, App>, path: String) -> Cmd<i64> {
    let db = app.db_path.clone();
    #[cfg(not(target_os = "android"))]
    let decoder = app.decoder.clone();
    blocking(move || {
        let mut conn = database::connect(&db).map_err(error)?;
        let path = Path::new(&path);
        if path.metadata().map_err(error)?.len() > 8_000_000 { return Err("Playlist exceeds 8 MB".into()); }
        let bytes = std::fs::read(path).map_err(error)?;
        let text = String::from_utf8_lossy(&bytes);
        #[cfg(not(target_os = "android"))]
        let dir = path.parent().unwrap_or(Path::new("."));
        #[cfg(not(target_os = "android"))]
        let mut ids = Vec::new();
        #[cfg(target_os = "android")]
        let ids = playlist::indexed_paths(&conn,&text).map_err(error)?;
        #[cfg(not(target_os = "android"))]
        for entry in playlist::paths(&text,dir) {
            if let Ok(id) = library::import(&conn,&decoder,&entry,"") { ids.push(id); }
        }
        if ids.is_empty() { return Err("No local audio files in this playlist could be opened".into()); }
        let tx = conn.transaction().map_err(error)?;
        let id = playlist::create(&tx,path.file_stem().and_then(|s| s.to_str()).unwrap_or("Imported playlist"),None).map_err(error)?;
        for track in ids { playlist::append(&tx,id,track).map_err(error)?; }
        tx.commit().map_err(error)?;
        Ok(id)
    }).await
}

#[tauri::command]
async fn export_playlist(handle: tauri::AppHandle, app: State<'_, App>, id: i64) -> Cmd<bool> {
    #[cfg(not(target_os = "android"))]
    let _ = handle;
    let db = app.db_path.clone();
    blocking(move || {
        let conn = database::connect(&db).map_err(error)?;
        let name: String = conn.query_row("SELECT name FROM playlists WHERE id=?",[id],|r| r.get(0)).map_err(error)?;
        let name: String = name.chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).collect();
        #[cfg(not(target_os = "android"))]
        let Some(path) = rfd::FileDialog::new().add_filter("M3U playlist",&["m3u8","m3u"]).set_file_name(format!("{name}.m3u8")).save_file() else { return Ok(false); };
        #[cfg(target_os = "android")]
        let path = handle.path().app_cache_dir().map_err(error)?.join(format!("playlist-{id}.m3u8"));
        playlist::export(&conn,id,&path).map_err(error)?;
        #[cfg(target_os = "android")]
        return media::save(&handle, path, name);
        #[cfg(not(target_os = "android"))]
        Ok(true)
    }).await
}

#[tauri::command]
fn play(app: State<App>, id: i64, offset: f64, device: Option<usize>, rate: Option<u32>, paused: bool, next_id: Option<i64>) -> Cmd<()> {
    let conn = app.db.lock().map_err(error)?;
    let track = database::track(&conn,id).map_err(error)?;
    let next = next_id.and_then(|next| database::track(&conn,next).ok());
    let offset = if track.duration > 0.1 { offset.clamp(0.0,track.duration-0.05) } else { offset.max(0.0) };
    app.engine.play(track,offset,device,rate,paused,next)
}

#[tauri::command]
fn successor(app: State<App>, id: Option<i64>) -> Cmd<()> {
    let conn = app.db.lock().map_err(error)?;
    app.engine.next(id.map(|id| database::track(&conn,id)).transpose().map_err(error)?);
    Ok(())
}

#[tauri::command]
fn pause(app: State<App>, paused: bool) { app.engine.pause(paused); }
#[tauri::command]
fn stop(app: State<App>) { app.engine.stop(); }
#[tauri::command]
fn volume(app: State<App>, value: f32) { app.engine.volume(value); }
#[tauri::command]
fn effects(app: State<App>, value: Effects, crossfade: f32) { app.engine.effects(value,crossfade); }
#[tauri::command]
fn playback(app: State<App>, visualize: bool, glow: Option<bool>) -> audio::Status {
    app.engine.display_status(visualize,glow.unwrap_or(false))
}
#[tauri::command]
async fn devices() -> Cmd<Vec<audio::OutputChoice>> { blocking(|| Ok(audio::devices())).await }

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn fullscreen(window: tauri::WebviewWindow, enabled: bool) -> Cmd<()> {
    window.set_fullscreen(enabled).map_err(error)
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn window_mode(window: tauri::WebviewWindow, mini: bool, top: bool) -> Cmd<()> {
    let min = if mini {(430.0,234.0)} else {(790.0,620.0)};
    window.set_min_size(Some(tauri::LogicalSize::new(min.0,min.1))).map_err(error)?;
    let size = if mini {(480.0,260.0)} else {(1180.0,780.0)};
    window.unmaximize().map_err(error)?;
    window.set_size(tauri::LogicalSize::new(size.0,size.1)).map_err(error)?;
    window.set_always_on_top(top).map_err(error)
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
fn top(window: tauri::WebviewWindow, value: bool) -> Cmd<()> { window.set_always_on_top(value).map_err(error) }

#[cfg(not(target_os = "android"))]
fn stage_files(app: &tauri::AppHandle, paths: impl IntoIterator<Item=PathBuf>) {
    let state = app.state::<App>();
    state.files.lock().unwrap().extend(paths.into_iter().filter(|p| p.is_file()).filter_map(|p| p.into_os_string().into_string().ok()));
    let _ = app.emit("files-arrived",());
}

fn smoke() -> Cmd<()> {
    let dir = std::env::var_os("AETHER_CODEC_DIR").filter(|value| !value.is_empty()).map(PathBuf::from)
        .unwrap_or_else(|| codec_dir(std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).as_deref().unwrap_or(Path::new("."))));
    Decoder::at(&dir).check()?;
    let conn = database::open(Path::new(":memory:")).map_err(error)?;
    let version: Option<String> = conn.query_row("SELECT sqlite_version()",[],|r| r.get(0)).optional().map_err(error)?;
    if version.is_none() || !include_str!("../ui/index.html").contains("Aether") { return Err("Package initialization failed".into()); }
    Ok(())
}

pub fn main() {
    if std::env::args_os().any(|arg| arg == "--smoke-test") {
        if let Err(e) = smoke() { eprintln!("{e}"); std::process::exit(1); }
        return;
    }
    #[cfg(not(target_os = "android"))]
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
    let builder = tauri::Builder::default();
    #[cfg(not(target_os = "android"))]
    let builder = builder.plugin(tauri_plugin_global_shortcut::Builder::new().build());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(media::plugin());
    let builder = builder
        .setup(|app| {
            let data = match std::env::var_os("AETHER_UI_SMOKE_DIR") {
                Some(dir) => PathBuf::from(dir),
                None => app.path().app_data_dir()?,
            };
            std::fs::create_dir_all(&data)?;
            let db_path = data.join("library.db");
            let log = data.join("aether.log");
            diagnostic(&log,concat!("Aether ",env!("CARGO_PKG_VERSION")," starting"));
            let conn = database::open(&db_path).map_err(|e| std::io::Error::other(e.to_string()))?;
            #[cfg(not(target_os = "android"))]
            let decoder = Decoder::at(&codec_dir(&app.path().resource_dir()?));
            #[cfg(target_os = "android")]
            let decoder = Decoder::at(&PathBuf::from(std::env::var_os("AETHER_NATIVE_DIR").ok_or("Missing Android native library directory")?));
            let handle = app.handle().clone();
            let scan = library::start_with_status(db_path.clone(),decoder.clone(),move |update, status| {
                diagnostic(&log,status);
                let _ = handle.emit("scan-status",update);
            });
            let files = std::env::args_os().skip(1).map(PathBuf::from).filter(|p| p.is_file()).filter_map(|p| p.into_os_string().into_string().ok()).collect();
            let engine = Engine::new(decoder.clone());
            app.manage(App { db:Mutex::new(conn),db_path,decoder,scan,engine,files:Mutex::new(files) });
            #[cfg(not(target_os = "android"))]
            if std::env::var_os("AETHER_UI_SMOKE_DIR").is_none() { media::install(app.handle()); }
            #[cfg(not(target_os = "android"))]
            for (keys, action) in [("CommandOrControl+Shift+Space","toggle"),("CommandOrControl+Shift+Right","next"),("CommandOrControl+Shift+Left","previous")] {
                let _ = app.global_shortcut().on_shortcut(keys,move |app,_,event| {
                    if event.state == ShortcutState::Pressed { let _ = app.emit("transport-shortcut",action); }
                });
            }
            Ok(())
        });
    #[cfg(not(target_os = "android"))]
    let builder = builder.on_webview_event(|window,event| {
            if let WebviewEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                stage_files(window.app_handle(),paths.iter().cloned());
            }
        });
    let builder = builder.invoke_handler(tauri::generate_handler![init,pending_files,frontend_ready,settings,browse,groups,track_ids,playlist_order,get_track,get_tracks,art,set_artwork,file_dialog,add_root,remove_root,refresh,import_files,
            favorite,record,update_tags,find_metadata,apply_metadata,autoeq_file,find_lyrics,get_lyrics,save_lyrics,playlists,playlist_action,import_playlist,export_playlist,play,successor,pause,stop,volume,effects,
            playback,devices,window_mode,fullscreen,top,media::media_state]);
    builder.build(tauri::generate_context!()).expect("Failed to initialize Aether").run(|_app,_event| {
        #[cfg(target_os="macos")]
        if let tauri::RunEvent::Opened { urls } = _event {
            stage_files(_app,urls.into_iter().filter_map(|url| url.to_file_path().ok()));
        }
    });
}

