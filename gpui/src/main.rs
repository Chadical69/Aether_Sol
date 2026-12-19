#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod media;

use aether::{audio::{self, Engine}, database::{self, Group, Search, Tags}, decoder::{executable, Decoder, Track}, dsp::Effects, library, lyrics, metadata, playlist};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use std::{path::{Path, PathBuf}, sync::{mpsc::Sender, Mutex}};

struct Core {
    db: Mutex<Connection>,
    db_path: PathBuf,
    decoder: Decoder,
    scan: Sender<library::Request>,
    engine: Engine,
    files: Mutex<Vec<String>>,
}

type Cmd<T> = Result<T, String>;
fn error(e: impl std::fmt::Display) -> String { e.to_string() }

fn diagnostic(path: &Path, message: &str) {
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

#[derive(Serialize)]
struct Init { roots: Vec<String>, prefs: Value, session: Value, playlists: Vec<playlist::Playlist>, favorites: Vec<i64>, files: Vec<String>, version: String }

fn init(app: &Core) -> Cmd<Init> {
    let conn = app.db.lock().map_err(error)?;
    let mut st = conn.prepare("SELECT id FROM favorites").map_err(error)?;
    let favorites = st.query_map([], |r| r.get(0)).map_err(error)?.collect::<rusqlite::Result<Vec<_>>>().map_err(error)?;
    Ok(Init { roots:library::roots(&conn).map_err(error)?, prefs:database::setting(&conn,"preferences").map_err(error)?,
        session:database::setting(&conn,"session").map_err(error)?, playlists:playlist::list(&conn).map_err(error)?,
        favorites, files:std::mem::take(&mut *app.files.lock().map_err(error)?), version:env!("CARGO_PKG_VERSION").into() })
}

fn settings(app: &Core, key: String, value: Value) -> Cmd<()> {
    if !matches!(key.as_str(),"session"|"preferences") { return Err("Unknown setting".into()); }
    database::put_setting(&*app.db.lock().map_err(error)?,&key,&value).map_err(error)
}

fn browse(app: &Core, view: String, filter: String, text: String, sort: String, offset: u32) -> Cmd<Search> {
    let db = app.db_path.clone();
    {
        let db = database::connect(&db).map_err(error)?;
        if view == "playlist" { return playlist::tracks(&db,filter.parse().map_err(error)?,&text,offset).map_err(error); }
        database::query(&db,&view,&filter,&text,&sort,offset).map_err(error)
    }
}

fn groups(app: &Core, view: String, limit: u32, offset: u32) -> Cmd<Vec<Group>> {
    let db = app.db_path.clone();
    database::groups(&database::connect(&db).map_err(error)?,&view,limit,offset).map_err(error)
}

fn track_ids(app: &Core, view: String, filter: String, text: String, sort: String) -> Cmd<Vec<i64>> {
    let db = app.db_path.clone();
    {
        let conn = database::connect(&db).map_err(error)?;
        if view == "playlist" { return playlist::ids(&conn,filter.parse().map_err(error)?).map_err(error); }
        database::ids(&conn,&view,&filter,&text,&sort).map_err(error)
    }
}

fn playlist_order(app: &Core, id: i64, from: usize, to: Option<usize>) -> Cmd<()> {
    playlist::move_or_remove(&mut *app.db.lock().map_err(error)?,id,from,to).map_err(error)
}

fn get_track(app: &Core, id: i64) -> Cmd<Track> { database::track(&*app.db.lock().map_err(error)?,id).map_err(error) }

fn art(app: &Core, id: i64) -> Cmd<Vec<u8>> {
    let decoder = app.decoder.clone();
    let db = app.db_path.clone();
    {
        let conn = database::connect(&db).map_err(error)?;
        let bytes = match database::artwork_override(&conn,id).map_err(error)? {
            Some(bytes) => bytes,
            None => decoder.artwork(&database::track(&conn,id).map_err(error)?)?,
        };
        Ok(bytes)
    }
}

fn image_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\xff\xd8\xff") { Some("jpeg") }
    else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") { Some("png") }
    else { None }
}

fn set_artwork(app: &Core, id: i64, path: Option<String>) -> Cmd<()> {
    let db = app.db_path.clone();
    let decoder = app.decoder.clone();
    {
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
    }
}

fn file_dialog(kind: String) -> Cmd<Vec<String>> {
    {
        let dialog = rfd::FileDialog::new();
        let paths = match kind.as_str() {
            "folders" => dialog.pick_folders(),
            "playlist" => dialog.add_filter("M3U playlist", &["m3u","m3u8"]).pick_files(),
            "artwork" => dialog.add_filter("Artwork image", &["jpg","jpeg","png"]).pick_files(),
            "audio" => dialog.pick_files(),
            _ => return Err("Unknown file dialog".into()),
        };
        Ok(paths.unwrap_or_default().into_iter().filter_map(|p| p.into_os_string().into_string().ok()).collect())
    }
}

fn add_root(app: &Core, path: String) -> Cmd<Vec<String>> {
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

fn remove_root(app: &Core, path: String) -> Cmd<Vec<String>> {
    let mut conn = app.db.lock().map_err(error)?;
    let tx = conn.transaction().map_err(error)?;
    tx.execute("DELETE FROM tracks WHERE root=?",[&path]).map_err(error)?;
    tx.execute("DELETE FROM roots WHERE path=?",[&path]).map_err(error)?;
    tx.commit().map_err(error)?;
    let _ = app.scan.send(library::Request::Changed(Vec::new()));
    library::roots(&conn).map_err(error)
}

fn refresh(app: &Core) -> Cmd<()> { app.scan.send(library::Request::Refresh(None)).map_err(error) }

#[derive(Serialize)]
struct Imported { ids: Vec<i64>, failures: Vec<String> }

fn import_files(app: &Core, paths: Vec<String>) -> Cmd<Imported> {
    let db = app.db_path.clone();
    let decoder = app.decoder.clone();
    {
        let conn = database::connect(&db).map_err(error)?;
        let mut result = Imported { ids:Vec::new(),failures:Vec::new() };
        for path in paths {
            let file = Path::new(&path);
            if !file.is_file() { result.failures.push(format!("Unavailable file: {path}")); continue; }
            match library::import(&conn,&decoder,file,"") { Ok(id) => result.ids.push(id), Err(e) => result.failures.push(e.to_string()) }
        }
        Ok(result)
    }
}

fn favorite(app: &Core, id: i64, value: bool) -> Cmd<()> {
    let conn = app.db.lock().map_err(error)?;
    conn.execute(if value {"INSERT OR IGNORE INTO favorites VALUES(?)"} else {"DELETE FROM favorites WHERE id=?"},[id]).map_err(error)?;
    Ok(())
}

fn record(app: &Core, id: i64) -> Cmd<()> {
    app.db.lock().map_err(error)?.execute("INSERT INTO history VALUES(?,unixepoch()) ON CONFLICT(id) DO UPDATE SET played=excluded.played",[id]).map_err(error)?;
    Ok(())
}

fn update_tags(app: &Core, id: i64, tags: Tags) -> Cmd<Track> {
    let mut conn = app.db.lock().map_err(error)?;
    database::edit(&mut conn,id,tags).map_err(error)?;
    database::track(&conn,id).map_err(error)
}

fn metadata_enabled(conn: &Connection) -> Cmd<()> {
    let prefs = database::setting(conn,"preferences").map_err(error)?;
    if prefs["metadata"] != "musicbrainz" { return Err("Enable MusicBrainz in Settings to look up metadata".into()); }
    Ok(())
}

fn find_metadata(app: &Core, id: i64) -> Cmd<Vec<metadata::Match>> {
    let db = app.db_path.clone();
    {
        let conn = database::connect(&db).map_err(error)?;
        metadata_enabled(&conn)?;
        let track = database::track(&conn,id).map_err(error)?;
        drop(conn);
        metadata::search(&track)
    }
}

fn apply_metadata(app: &Core, id: i64, tags: Tags, release: Option<String>) -> Cmd<Track> {
    let db = app.db_path.clone();
    {
        let mut conn = database::connect(&db).map_err(error)?;
        metadata_enabled(&conn)?;
        let cover = release.as_deref().map(metadata::cover).transpose()?;
        if cover.as_deref().is_some_and(|bytes| image_kind(bytes).is_none()) {
            return Err("The cover service returned an unsupported image".into());
        }
        database::edit_with_artwork(&mut conn,id,tags,cover.as_deref()).map_err(error)?;
        database::track(&conn,id).map_err(error)
    }
}

fn autoeq_file(path: Option<[String; 3]>) -> Cmd<String> {
    metadata::autoeq_file(path)
}

fn find_lyrics(app: &Core, id: i64) -> Cmd<Vec<metadata::LyricMatch>> {
    let db = app.db_path.clone();
    {
        let track = database::track(&database::connect(&db).map_err(error)?,id).map_err(error)?;
        metadata::find_lyrics(&track)
    }
}

fn get_lyrics(app: &Core, id: i64) -> Cmd<String> {
    let db = app.db_path.clone();
    let decoder = app.decoder.clone();
    {
        let conn = database::connect(&db).map_err(error)?;
        let track = database::track(&conn,id).map_err(error)?;
        lyrics::read(&conn,&decoder,&track).map_err(error)
    }
}

fn save_lyrics(app: &Core, id: i64, text: String) -> Cmd<()> {
    if text.len() > 500_000 { return Err("Lyrics are limited to 500 KB".into()); }
    app.db.lock().map_err(error)?.execute("INSERT INTO lyric_overrides VALUES(?,?) ON CONFLICT(id) DO UPDATE SET text=excluded.text",params![id,text]).map_err(error)?;
    Ok(())
}

fn playlists(app: &Core) -> Cmd<Vec<playlist::Playlist>> { playlist::list(&*app.db.lock().map_err(error)?).map_err(error) }

fn playlist_action(app: &Core, action: String, id: Option<i64>, name: Option<String>, rule: Option<String>, tracks: Option<Vec<i64>>) -> Cmd<i64> {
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

fn import_playlist(app: &Core, path: String) -> Cmd<i64> {
    let db = app.db_path.clone(); let decoder = app.decoder.clone();
    {
        let mut conn = database::connect(&db).map_err(error)?;
        let path = Path::new(&path);
        if path.metadata().map_err(error)?.len() > 8_000_000 { return Err("Playlist exceeds 8 MB".into()); }
        let bytes = std::fs::read(path).map_err(error)?;
        let text = String::from_utf8_lossy(&bytes);
        let dir = path.parent().unwrap_or(Path::new("."));
        let mut ids = Vec::new();
        for entry in playlist::paths(&text,dir) {
            if let Ok(id) = library::import(&conn,&decoder,&entry,"") { ids.push(id); }
        }
        if ids.is_empty() { return Err("No local audio files in this playlist could be opened".into()); }
        let tx = conn.transaction().map_err(error)?;
        let id = playlist::create(&tx,path.file_stem().and_then(|s| s.to_str()).unwrap_or("Imported playlist"),None).map_err(error)?;
        for track in ids { playlist::append(&tx,id,track).map_err(error)?; }
        tx.commit().map_err(error)?;
        Ok(id)
    }
}

fn export_playlist(app: &Core, id: i64) -> Cmd<bool> {
    let db = app.db_path.clone();
    {
        let conn = database::connect(&db).map_err(error)?;
        let name: String = conn.query_row("SELECT name FROM playlists WHERE id=?",[id],|r| r.get(0)).map_err(error)?;
        let name: String = name.chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).collect();
        let Some(path) = rfd::FileDialog::new().add_filter("M3U playlist",&["m3u8","m3u"]).set_file_name(format!("{name}.m3u8")).save_file() else { return Ok(false); };
        playlist::export(&conn,id,&path).map_err(error)?;
        Ok(true)
    }
}

fn play(app: &Core, id: i64, offset: f64, device: Option<usize>, rate: Option<u32>, paused: bool, next_id: Option<i64>) -> Cmd<()> {
    let conn = app.db.lock().map_err(error)?;
    let track = database::track(&conn,id).map_err(error)?;
    let next = next_id.and_then(|next| database::track(&conn,next).ok());
    let offset = if track.duration > 0.1 { offset.clamp(0.0,track.duration-0.05) } else { offset.max(0.0) };
    app.engine.play(track,offset,device,rate,paused,next)
}

fn successor(app: &Core, id: Option<i64>) -> Cmd<()> {
    let conn = app.db.lock().map_err(error)?;
    app.engine.next(id.map(|id| database::track(&conn,id)).transpose().map_err(error)?);
    Ok(())
}

fn smoke() -> Cmd<()> {
    let dir = std::env::var_os("AETHER_CODEC_DIR").filter(|value| !value.is_empty()).map(PathBuf::from)
        .unwrap_or_else(|| codec_dir(std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).as_deref().unwrap_or(Path::new("."))));
    Decoder::at(&dir).check()?;
    picture(include_bytes!("../../ui/assets/hero.jpg"),1600)?;
    picture(include_bytes!("../../ui/assets/mark.png"),96)?;
    let conn = database::open(Path::new(":memory:")).map_err(error)?;
    let version: Option<String> = conn.query_row("SELECT sqlite_version()",[],|r| r.get(0)).optional().map_err(error)?;
    if version.is_none() { return Err("Package initialization failed".into()); }
    Ok(())
}

mod model;
mod view;
mod icons;
mod spectrum;
use model::{Queue,Line};
use gpui::{prelude::*, Application, Bounds, Window, WindowBounds, WindowOptions, Context, FocusHandle, RenderImage, px, size, Timer};
use std::{sync::Arc,time::{Duration,Instant}};
use serde_json::json;
use raw_window_handle::{HasWindowHandle,RawWindowHandle};

type Picture=Arc<RenderImage>;
fn picture(bytes:&[u8],limit:u32)->Cmd<(Picture,u32)>{
    let mut reader=image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(error)?;
    let mut limits=image::Limits::default();
    limits.max_alloc=Some(96*1024*1024);
    limits.max_image_width=Some(8192);
    limits.max_image_height=Some(8192);
    reader.limits(limits);
    let mut pixels=reader.decode().map_err(error)?.thumbnail(limit,limit).into_rgba8();
    let mut color=0xe4ab68;
    let mut best=0;
    for p in pixels.pixels_mut(){
        let [r,g,b,a]=p.0;
        let high=r.max(g).max(b);
        let score=u32::from(high-r.min(g).min(b))*u32::from(high)*u32::from(a);
        if score>best{best=score;color=u32::from_be_bytes([0,r,g,b])}
        p.0=[b,g,r,a];
    }
    Ok((Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])),color))
}
#[derive(Clone,Default,PartialEq)]
struct Page {
    view:&'static str, filter:String, title:String, search:String, sort:String, offset:usize,
}
impl Page {
    fn new(view:&'static str)->Self {Self{view,..Default::default()}}
    fn grouped(&self)->bool {matches!(self.view,"albums"|"artists"|"genres"|"folders") && self.title.is_empty()}
}
struct Player {
    core:Arc<Core>, focus:FocusHandle, prefs:Value, fx:Effects, queue:Queue,
    track:Option<Track>, running:bool, playing:bool, timer:bool, transition:u64,
    last_save:Instant, sleep:Option<Instant>, mouse:Instant, full:bool, mini:bool,
    page:Page, back:Vec<Page>, forward:Vec<Page>, rows:Vec<Track>, total:usize,
    groups:Vec<Group>, history:Vec<Track>, roots:Vec<String>, lists:Vec<playlist::Playlist>,
    favorites:std::collections::HashSet<i64>, devices:Vec<audio::OutputChoice>,
    cover:Option<Picture>, hero:Picture, mark:Picture, old:Vec<Picture>, tint:u32,
    thumbs:std::collections::HashMap<i64,Picture>, generation:u64, artwork_epoch:u64,
    lines:Vec<Line>, lyrics:String, wave:Vec<f32>, spectrum:spectrum::Spectrum, glow:f32,
    follow:bool, row_index:usize, cursor:usize, notice:String, input:Option<(&'static str,String)>, matches:Vec<metadata::Match>,
    results:Vec<metadata::LyricMatch>, profiles:Vec<(String,[String;3])>, preview:Option<usize>,
    selected:i64, muted:bool, output:String,
}
type Cx<'a>=Context<'a,Player>;
fn hwnd(w:&Window)->Option<*mut std::ffi::c_void>{
    match HasWindowHandle::window_handle(w).ok()?.as_raw(){
        RawWindowHandle::Win32(h)=>Some(h.hwnd.get() as _), _=>None
    }
}
fn pin(w:&Window,on:bool){
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    if let Some(h)=hwnd(w){
        unsafe {SetWindowPos(h,if on{HWND_TOPMOST}else{HWND_NOTOPMOST},0,0,0,0,SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE);}
    }
}

impl Player {
    fn work<T:Send+'static>(&self,cx:&mut Cx,job:impl FnOnce(&Core)->Cmd<T>+Send+'static,
        done:impl FnOnce(&mut Self,T,&mut Cx)->Cmd<()>+'static){
        let core=self.core.clone();
        let task=cx.background_spawn(async move {job(&core)});
        cx.spawn(async move |this,cx|{
            let result=task.await;
            let _=this.update(cx,|s,cx|{
                if let Err(e)=result.and_then(|x|done(s,x,cx)){s.notice=e}
                cx.notify();
            });
        }).detach();
    }

    fn navigate(&mut self,p:Page,cx:&mut Cx){
        if self.page!=p {
            self.back.push(std::mem::replace(&mut self.page,p));
            self.forward.clear();
            self.row_index=self.page.offset;
        }
        self.reload(cx);
    }
    fn reload(&mut self,cx:&mut Cx){
        self.generation+=1;
        let gen=self.generation;
        self.old.extend(self.thumbs.drain().map(|(_,v)|v));
        self.rows.clear();
        self.history.clear();
        self.groups.clear();
        self.total=0;
        let p=self.page.clone();
        let start=p.offset;
        if p.view=="settings"{
            self.work(cx,|_|Ok(audio::devices()),|s,d,_|{s.devices=d;Ok(())});
            return
        }
        if p.view=="edit"{if let Ok(t)=get_track(&self.core,self.selected){self.rows.push(t)}return}
        if matches!(p.view,"now"|"lists"|"lyrics"|"profiles"|"metadata"){return}
        let q=if p.view=="queue"{self.queue.items.iter().skip(start).take(150).copied().collect()}else{vec![]};
        let n=self.queue.items.len();
        self.work(cx,move|a|{
            let mut g=vec![];
            let mut h=vec![];
            let r=if p.grouped(){
                g=groups(a,p.view.into(),150,start as u32)?;
                Search{tracks:vec![],total:(start+g.len()+usize::from(g.len()==150)) as u64}
            }else if p.view=="queue"{
                Search{tracks:q.into_iter().map(|id|get_track(a,id)).collect::<Cmd<_>>()?,total:n as u64}
            }else{
                if p.view=="home"{
                    g=groups(a,"recent_albums".into(),5,0)?;
                    h=browse(a,"history".into(),String::new(),String::new(),String::new(),0)?.tracks;
                    h.truncate(5);
                }
                browse(a,p.view.into(),p.filter,p.search,p.sort,start as u32)?
            };
            Ok((r,g,h))
        },move|s,(r,g,h),cx|{
            if gen!=s.generation{return Ok(())}
            s.total=r.total as usize;
            s.rows=r.tracks;
            s.groups=g;
            s.history=h;
            let ids:Vec<_>=s.groups.iter().map(|g|g.id).chain(s.history.iter().chain(&s.rows).map(|t|t.id)).take(18).collect();
            let mut seen=std::collections::HashSet::new();
            let mut ids=ids.into_iter().filter(|id|seen.insert(*id)).collect::<Vec<_>>().into_iter();
            s.thumbnail(ids.next(),ids,gen,cx);
            Ok(())
        });
    }
    fn thumbnail(&self,id:Option<i64>,mut rest:std::vec::IntoIter<i64>,gen:u64,cx:&mut Cx){
        let Some(id)=id else{return};
        self.work(cx,move|a|Ok(art(a,id).ok().and_then(|b|picture(&b,240).ok())),move|s,img,cx|{
            if gen==s.generation{
                if let Some((pic,_))=img{s.thumbs.insert(id,pic);}
                s.thumbnail(rest.next(),rest,gen,cx);
            }
            Ok(())
        })
    }
    fn import(&mut self,paths:Vec<String>,cx:&mut Cx){
        self.work(cx,move|a|import_files(a,paths),|s,r,cx|{
            s.reload(cx);
            if !r.ids.is_empty(){s.replace(r.ids,0,cx)?;}
            if let Some(err)=r.failures.first(){s.notice=err.clone()}
            Ok(())
        });
    }
    fn choose(&mut self,kind:&'static str,cx:&mut Cx){
        let id=self.selected;
        self.work(cx,move|_|file_dialog(kind.into()),move|s,paths,cx|{
            if paths.is_empty(){return Ok(())}
            match kind{
                "audio"=>s.import(paths,cx),
                "folders"=>for path in paths{s.roots=add_root(&s.core,path)?},
                "playlist"=>s.work(cx,move|a|{for p in paths{import_playlist(a,p)?;}playlists(a)},|s,l,cx|{s.lists=l;s.navigate(Page::new("lists"),cx);Ok(())}),
                _=>s.artwork(id,paths.into_iter().next(),cx)
            }
            Ok(())
        });
    }
    fn artwork(&self,id:i64,path:Option<String>,cx:&mut Cx){
        self.work(cx,move|a|set_artwork(a,id,path),move|s,_,cx|s.changed(id,cx))
    }
    fn changed(&mut self,id:i64,cx:&mut Cx)->Cmd<()>{
        if self.track.as_ref().is_some_and(|t|t.id==id){self.load(id,cx)?}
        self.reload(cx);
        Ok(())
    }
    fn load(&mut self,id:i64,cx:&mut Cx)->Cmd<()>{
        self.track=Some(get_track(&self.core,id)?);
        self.artwork_epoch+=1;
        self.follow=true;
        let epoch=self.artwork_epoch;
        self.old.extend(self.cover.take());
        self.lines.clear();
        self.lyrics.clear();
        self.tint=0xe4ab68;
        self.work(cx,move|a|get_lyrics(a,id),move|s,text,_|{
            if epoch==s.artwork_epoch{s.lines=model::parse(&text);s.lyrics=text}
            Ok(())
        });
        self.work(cx,move|a|{
            let bytes=art(a,id)?;
            if bytes.is_empty(){Ok(None)}else{picture(&bytes,768).map(Some)}
        },move|s,img,_|{
            if epoch==s.artwork_epoch{
                if let Some((pic,color))=img{s.cover=Some(pic);s.tint=color}
            }
            Ok(())
        });
        self.media();
        Ok(())
    }
    fn alert(&mut self,cx:&mut Cx){
        if self.prefs["notifications"]!=true{return}
        if let Some(t)=&self.track{
            let msg=format!("Now playing · {} — {}",t.title,t.artist);
            self.notice=msg.clone();
            cx.spawn(async move |this,cx|{
                Timer::after(Duration::from_secs(4)).await;
                let _=this.update(cx,|s,cx|if s.notice==msg{s.notice.clear();cx.notify()});
            }).detach();
        }
    }
    fn media(&self){media::media_state(self.track.as_ref(),self.playing,self.running,self.queue.position)}
    fn save(&self)->Cmd<()>{
        let mut v=serde_json::to_value(&self.queue).map_err(error)?;
        v["id"]=json!(self.track.as_ref().map(|t|t.id));
        settings(&self.core,"session".into(),v)
    }
    fn apply(&mut self)->Cmd<()>{
        self.prefs["fx"]=json!(self.fx);
        self.core.engine.effects(self.fx.clone(),self.prefs["crossfade"].as_f64().unwrap_or(0.) as f32);
        self.core.engine.volume(if self.muted{0.}else{self.prefs["volume"].as_f64().unwrap_or(0.8) as f32});
        settings(&self.core,"preferences".into(),self.prefs.clone())
    }
    fn buffer(&mut self)->Cmd<()>{
        let i=self.queue.next(true);
        successor(&self.core,i.map(|j|self.queue.items[j]))?;
        self.save()
    }
    fn replace(&mut self,ids:Vec<i64>,i:usize,cx:&mut Cx)->Cmd<()>{
        if i>=ids.len(){return Err("No tracks to play".into())}
        self.queue.items=ids;
        self.queue.index=i;
        self.queue.reset();
        self.start(i,0.,false,cx)
    }
    fn play_page(&mut self,i:usize,cx:&mut Cx){
        let p=self.page.clone();
        self.work(cx,move|a|track_ids(a,p.view.into(),p.filter,p.search,p.sort),move|s,ids,cx|s.replace(ids,i,cx));
    }
    fn start(&mut self,i:usize,pos:f64,paused:bool,cx:&mut Cx)->Cmd<()>{
        let id=*self.queue.items.get(i).ok_or("Choose a track first")?;
        let changed=self.track.as_ref().map(|t|t.id)!=Some(id);
        get_track(&self.core,id)?;
        self.queue.select(i);
        self.queue.position=pos.max(0.);
        let next=self.queue.next(true).map(|j|self.queue.items[j]);
        play(&self.core,id,self.queue.position,self.prefs["device"].as_u64().map(|d|d as usize),
            self.prefs["rate"].as_u64().map(|r|r as u32),paused,next)?;
        self.running=true;
        self.playing=!paused;
        self.transition=0;
        self.schedule(cx);
        if changed {self.load(id,cx)?}else{self.media()}
        if !paused {record(&self.core,id)?;if changed{self.alert(cx)}}
        self.save()
    }
    fn transport(&mut self,act:&str,v:f64,cx:&mut Cx)->Cmd<()>{
        let i=self.queue.index;
        match act{
            "next"|"auto"=>if let Some(j)=self.queue.next(act=="auto"){return self.start(j,0.,false,cx)}else if act=="auto"{return self.transport("stop",0.,cx)},
            "previous"=>return self.start(if self.queue.position>3.{i}else{i.saturating_sub(1)},0.,false,cx),
            "position"|"relative"=>return self.start(i,if act=="relative"{self.queue.position+v}else{v},!self.playing,cx),
            "stop"=>{self.core.engine.stop();self.running=false;self.playing=false;self.queue.position=0.;}
            "volume"=>{self.muted=false;self.prefs["volume"]=json!(v.clamp(0.,1.));return self.apply()}
            "toggle"|"play"|"pause"=>{
                let go=act=="play" || (act=="toggle" && !self.playing);
                if !self.running && go{return self.start(i,self.queue.position,false,cx)}
                if !go{self.glow=0.;self.wave.clear();self.spectrum.bins.fill(0.);self.core.engine.status(false);}
                self.playing=go;
                self.core.engine.pause(!go);
                if go{self.schedule(cx)}
            }
            _=>()
        }
        self.media();
        self.save()
    }
    fn schedule(&mut self,cx:&mut Cx){
        if self.timer{return}
        self.timer=true;
        cx.spawn(async move |this,cx|{
            let mut delay=70;
            loop {
                Timer::after(Duration::from_millis(delay)).await;
                let Ok(Some(ms))=this.update(cx,|s,cx|{
                    if !s.playing{s.timer=false;return None}
                    let visual=s.full || (!s.mini && s.page.view=="now" && s.prefs["visual"]!="off");
                    if let Err(e)=s.tick(visual,cx){s.playing=false;s.running=false;s.core.engine.stop();s.notice=e;s.media()}
                    cx.notify();
                    Some(if visual{50}else if s.mini || s.page.view=="now"{150}else{500})
                }) else {break};
                delay=ms;
            }
        }).detach();
    }
    fn tick(&mut self,visual:bool,cx:&mut Cx)->Cmd<()>{
        if self.sleep.is_some_and(|t|Instant::now()>=t){self.sleep=None;return self.transport("pause",0.,cx)}
        let st=self.core.engine.status(visual);
        if let Some(e)=st.error{return Err(e)}
        self.queue.position=st.position;
        if st.transition!=self.transition{
            self.transition=st.transition;
            let j=self.queue.next(true).filter(|&i|self.queue.items[i]==st.id as i64)
                .or_else(||self.queue.items.iter().position(|&id|id==st.id as i64)).ok_or("Queue changed during playback")?;
            self.queue.select(j);
            self.queue.position=st.position;
            self.load(st.id as i64,cx)?;
            self.buffer()?;
            record(&self.core,st.id as i64)?;self.alert(cx);
        }
        if st.ended{return self.transport("auto",0.,cx)}
        if let Some(ref d)=st.output {
            if self.output.is_empty(){self.output=format!("{} · {} Hz · {} bit",d.name,d.rate,d.depth)}
        }
        if visual{
            let rms=(st.wave.iter().map(|x|x*x).sum::<f32>()/st.wave.len().max(1) as f32).sqrt();
            self.glow=(self.glow*0.82).max((rms*4.).min(1.));
        }
        if visual && !self.full && !matches!(self.prefs["visual"].as_str(),Some("wave"|"minimal")){
            self.spectrum.update(&st.wave,st.output.as_ref().map_or(48000,|d|d.rate));
        }
        self.wave=st.wave;
        if self.last_save.elapsed().as_secs()>=15{self.last_save=Instant::now();self.save()?}
        Ok(())
    }
}
impl Drop for Player {
    fn drop(&mut self){self.core.engine.stop();let _=self.save();}
}

fn snapshot(profile:&Path)->Cmd<PathBuf>{
    let data=profile.join("audio.aether.player.gpui");
    std::fs::create_dir_all(&data).map_err(error)?;
    let source=profile.join("audio.aether.player/library.db");
    let dest=data.join("library.db");
    if source.is_file() && !dest.exists(){
        let db=Connection::open_with_flags(source,rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(error)?;
        let tmp=tempfile::NamedTempFile::new_in(&data).map_err(error)?;
        db.backup(rusqlite::DatabaseName::Main,tmp.path(),None).map_err(error)?;
        if let Err(e)=tmp.persist_noclobber(&dest){
            if !dest.is_file(){return Err(error(e))}
        }
    }
    Ok(data)
}
#[test]
fn database_is_copied_only_once(){
    let profile=tempfile::tempdir().unwrap();
    let old=profile.path().join("audio.aether.player");
    std::fs::create_dir(&old).unwrap();
    let db=database::open(&old.join("library.db")).unwrap();
    database::put_setting(&db,"preferences",&json!({"theme":"light"})).unwrap();
    let data=snapshot(profile.path()).unwrap();
    let native=database::open(&data.join("library.db")).unwrap();
    assert_eq!(database::setting(&native,"preferences").unwrap()["theme"],"light");
    database::put_setting(&native,"preferences",&json!({"theme":"aurora"})).unwrap();
    snapshot(profile.path()).unwrap();
    assert_eq!(database::setting(&native,"preferences").unwrap()["theme"],"aurora");
    assert_eq!(database::setting(&db,"preferences").unwrap()["theme"],"light");
}
fn launch()->Cmd<()>{
    let data=snapshot(Path::new(&std::env::var_os("APPDATA").ok_or("Missing Windows profile")?))?;
    let db_path=data.join("library.db");
    let db=Mutex::new(database::open(&db_path).map_err(error)?);
    let decoder=Decoder::at(&codec_dir(Path::new(".")));
    decoder.check()?;
    let (tx,rx)=async_channel::unbounded();
    let scan=library::start(db_path.clone(),decoder.clone(),move|msg|{
        diagnostic(&data.join("aether.log"),&msg);
        let _=tx.try_send(msg);
    });
    let files=Mutex::new(std::env::args().skip(1).filter(|p|Path::new(p).is_file()).collect());
    let core=Arc::new(Core{db,db_path,scan,engine:Engine::new(decoder.clone()),decoder,files});
    let initial=init(&core)?;
    let mut prefs=json!({"theme":"midnight","accent":"#e4ab68","volume":0.8,"visual":"bars","crossfade":0,"metadata":"off","presets":{}});
    if let Value::Object(saved)=initial.prefs{prefs.as_object_mut().unwrap().extend(saved)}
    let fx=serde_json::from_value(prefs["fx"].clone()).unwrap_or_default();
    let mut session=initial.session;
    if session["index"]==-1 {session["index"]=json!(0)}
    let mut queue:Queue=if session.is_null(){Queue::default()}else{serde_json::from_value(session).map_err(error)?};
    if queue.index>=queue.items.len(){queue.index=0}
    queue.reset();
    let hero=picture(include_bytes!("../../ui/assets/hero.jpg"),1600)?.0;
    let mark=picture(include_bytes!("../../ui/assets/mark.png"),96)?.0;
    Application::new().with_assets(icons::Icons).run(move|cx|{
        let bounds=Bounds::centered(None,size(px(1180.),px(780.)),cx);
        cx.on_window_closed(|cx|cx.quit()).detach();
        cx.open_window(WindowOptions{
            window_bounds:Some(WindowBounds::Windowed(bounds)),
            titlebar:Some(gpui::TitlebarOptions{title:Some("Aether".into()),..Default::default()}),
            window_min_size:Some(size(px(430.),px(234.))),..Default::default()
        },move|window,cx|cx.new(move|cx:&mut Cx|{
            let focus=cx.focus_handle();
            window.focus(&focus);
            let (actions,events)=async_channel::unbounded();
            media::install(hwnd(window),actions.clone());
            media::hotkeys(actions);
            let mut s=Player{
                core,focus,prefs,fx,queue,track:None,playing:false,running:false,timer:false,transition:0,
                last_save:Instant::now(),sleep:None,mouse:Instant::now(),full:false,mini:false,
                page:Page::new("home"),back:vec![],forward:vec![],rows:vec![],total:0,groups:vec![],history:vec![],
                roots:initial.roots,lists:initial.playlists,favorites:initial.favorites.into_iter().collect(),
                devices:vec![],cover:None,hero,mark,old:vec![],tint:0xe4ab68,thumbs:Default::default(),generation:0,
                artwork_epoch:0,lines:vec![],lyrics:String::new(),wave:vec![],spectrum:Default::default(),glow:0.,follow:true,row_index:0,cursor:0,notice:String::new(),
                input:None,matches:vec![],results:vec![],profiles:vec![],preview:None,selected:0,muted:false,output:String::new(),
            };
            pin(window,s.prefs["top"]==true);
            if let Err(e)=s.apply(){s.notice=e}
            if let Some(&id)=s.queue.items.get(s.queue.index){
                if let Err(e)=s.load(id,cx){s.notice=e}
            }
            s.reload(cx);
            if !initial.files.is_empty(){s.import(initial.files,cx)}
            cx.spawn(async move |this,cx|{
                while let Ok((act,v))=events.recv().await{
                    if this.update(cx,|s,cx|{
                        if let Err(e)=s.transport(act,v.unwrap_or(0.),cx){s.notice=e}
                        cx.notify()
                    }).is_err(){break}
                }
            }).detach();
            cx.spawn(async move |this,cx|{
                while let Ok(msg)=rx.recv().await{
                    if this.update(cx,|s,cx|{
                        if !msg.starts_with("Scanning "){s.reload(cx)}
                        s.notice=msg;
                        cx.notify()
                    }).is_err(){break}
                }
            }).detach();
            s
        })).expect("Open Aether window");
        cx.activate(true);
    });
    Ok(())
}
fn main(){
    let test=std::env::args_os().any(|arg|arg=="--smoke-test");
    if let Err(e)=if test{smoke()}else{launch()}{
        if !test{rfd::MessageDialog::new().set_title("Aether").set_description(&e).set_level(rfd::MessageLevel::Error).show();}
        eprintln!("{e}");
        std::process::exit(1);
    }
}
