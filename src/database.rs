use crate::decoder::Track;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::path::Path;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Serialize)]
pub struct Group { pub name: String, pub key: String, pub count: u32, pub id: i64, pub subtitle: String }

#[derive(Serialize)]
pub struct Search { pub tracks: Vec<Track>, pub total: u64 }

pub fn connect(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.execute_batch("PRAGMA foreign_keys=ON;")?;
    Ok(conn)
}

pub fn open(path: &Path) -> Result<Connection> {
    let conn = connect(path)?;
    conn.execute_batch("PRAGMA journal_mode=WAL;
        CREATE TABLE IF NOT EXISTS roots (path TEXT PRIMARY KEY);
        CREATE TABLE IF NOT EXISTS directory_stamps (root TEXT REFERENCES roots(path) ON DELETE CASCADE,
            path TEXT NOT NULL, stamp TEXT NOT NULL, PRIMARY KEY(root,path));
        CREATE TABLE IF NOT EXISTS tracks (
            id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL, root TEXT NOT NULL,
            title TEXT NOT NULL, artist TEXT NOT NULL, album TEXT NOT NULL, genre TEXT NOT NULL, folder TEXT NOT NULL,
            stamp TEXT NOT NULL, bytes INTEGER NOT NULL, added INTEGER NOT NULL DEFAULT(unixepoch()), data TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS tracks_root ON tracks(root);
        CREATE INDEX IF NOT EXISTS tracks_recent ON tracks(added DESC,id DESC);
        CREATE INDEX IF NOT EXISTS tracks_album_group ON tracks(album COLLATE NOCASE,
            COALESCE(NULLIF(json_extract(data,'$.album_artist'),''),artist) COLLATE NOCASE,added);
        CREATE INDEX IF NOT EXISTS tracks_album ON tracks(album COLLATE NOCASE);
        CREATE INDEX IF NOT EXISTS tracks_artist ON tracks(artist COLLATE NOCASE);
        CREATE INDEX IF NOT EXISTS tracks_genre ON tracks(genre COLLATE NOCASE);
        CREATE INDEX IF NOT EXISTS tracks_folder ON tracks(folder COLLATE NOCASE);
        CREATE INDEX IF NOT EXISTS tracks_duplicate ON tracks(bytes,title COLLATE NOCASE,artist COLLATE NOCASE);
        CREATE INDEX IF NOT EXISTS tracks_move ON tracks(root,stamp,bytes);
        CREATE VIRTUAL TABLE IF NOT EXISTS search_index USING fts5(title,artist,album,genre,path,content='tracks',content_rowid='id',tokenize='unicode61 remove_diacritics 2');
        CREATE TRIGGER IF NOT EXISTS tracks_ai AFTER INSERT ON tracks BEGIN
            INSERT INTO search_index(rowid,title,artist,album,genre,path) VALUES(new.id,new.title,new.artist,new.album,new.genre,new.path); END;
        CREATE TRIGGER IF NOT EXISTS tracks_ad AFTER DELETE ON tracks BEGIN
            INSERT INTO search_index(search_index,rowid,title,artist,album,genre,path) VALUES('delete',old.id,old.title,old.artist,old.album,old.genre,old.path); END;
        CREATE TRIGGER IF NOT EXISTS tracks_au AFTER UPDATE OF title,artist,album,genre,path ON tracks BEGIN
            INSERT INTO search_index(search_index,rowid,title,artist,album,genre,path) VALUES('delete',old.id,old.title,old.artist,old.album,old.genre,old.path);
            INSERT INTO search_index(rowid,title,artist,album,genre,path) VALUES(new.id,new.title,new.artist,new.album,new.genre,new.path); END;
        CREATE TABLE IF NOT EXISTS favorites (id INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE);
        CREATE TABLE IF NOT EXISTS history (id INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE, played INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS playlists (id INTEGER PRIMARY KEY, name TEXT NOT NULL, rule TEXT);
        CREATE TABLE IF NOT EXISTS playlist_tracks (playlist INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
            position INTEGER NOT NULL, track INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE, PRIMARY KEY(playlist,position));
        CREATE TABLE IF NOT EXISTS kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS lyric_overrides (id INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE, text TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS tag_overrides (id INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE, data TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS artwork_overrides (id INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE, image BLOB NOT NULL);
    ")?;
    Ok(conn)
}

pub fn store(conn: &Connection, track: &Track, root: &str, stamp: &str, bytes: u64) -> Result<()> {
    let folder = Path::new(&track.path).parent().and_then(Path::to_str).unwrap_or("");
    let edited: Option<String> = conn.query_row("SELECT data FROM tag_overrides WHERE id=(SELECT id FROM tracks WHERE path=?)", [&track.path], |row| row.get(0)).optional()?;
    let mut data = track.clone();
    if let Some(edited) = edited {
        let edited: Tags = serde_json::from_str(&edited)?;
        edited.apply(&mut data);
    }
    conn.execute("INSERT INTO tracks(path,root,title,artist,album,genre,folder,stamp,bytes,data)
        VALUES(?,?,?,?,?,?,?,?,?,?) ON CONFLICT(path) DO UPDATE SET root=excluded.root,title=excluded.title,artist=excluded.artist,
        album=excluded.album,genre=excluded.genre,folder=excluded.folder,stamp=excluded.stamp,bytes=excluded.bytes,data=excluded.data",
        params![data.path,root,data.title,data.artist,data.album,data.genre,folder,stamp,bytes,serde_json::to_string(&data)?])?;
    Ok(())
}

pub(crate) fn decode(id: i64, data: &str) -> Result<Track> {
    let mut track: Track = serde_json::from_str(data)?;
    track.id = id;
    Ok(track)
}

pub fn track(conn: &Connection, id: i64) -> Result<Track> {
    let data: String = conn.query_row("SELECT data FROM tracks WHERE id=?", [id], |r| r.get(0))?;
    decode(id, &data)
}

pub fn queue_tracks(conn: &Connection, ids: &[i64]) -> Result<Vec<Track>> {
    if ids.len() > 150 { return Err("Queue page exceeds 150 tracks".into()); }
    let mut stmt = conn.prepare("SELECT id,data FROM tracks WHERE id IN (SELECT value FROM json_each(?))")?;
    let mut rows = stmt.query([serde_json::to_string(ids)?])?;
    let mut tracks = Vec::new();
    while let Some(row) = rows.next()? {
        if let Ok(item) = decode(row.get(0)?, &row.get::<_,String>(1)?) { tracks.push(item); }
    }
    Ok(tracks)
}

pub fn phrase(value: &str) -> String {
    value.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(16)
        .map(|word| format!("\"{word}\"*")).collect::<Vec<_>>().join(" AND ")
}

const ALBUM_ARTIST: &str = "COALESCE(NULLIF(json_extract(t.data,'$.album_artist'),''),t.artist)";

fn selection(view: &str, filter: &str, text: &str, sort: &str) -> (String, Vec<String>, &'static str) {
    let mut from = match view {
        "history" => "FROM history h JOIN tracks t ON t.id=h.id WHERE 1=1",
        "favorites" => "FROM favorites f JOIN tracks t ON t.id=f.id WHERE 1=1",
        _ => "FROM tracks t WHERE 1=1",
    }.to_owned();
    let mut args = Vec::new();
    let term = phrase(text);
    if !term.is_empty() {
        from.push_str(" AND t.id IN (SELECT rowid FROM search_index WHERE search_index MATCH ?)");
        args.push(term);
    }
    let condition = match view {
        "albums" => " AND t.album=? COLLATE NOCASE",
        "artists" => " AND t.artist=? COLLATE NOCASE",
        "genres" => " AND t.genre=? COLLATE NOCASE",
        "folders" => " AND t.folder=? COLLATE NOCASE",
        "playlist" => " AND EXISTS(SELECT 1 FROM playlist_tracks p WHERE p.playlist=CAST(? AS INTEGER) AND p.track=t.id)",
        "duplicates" => " AND EXISTS(SELECT 1 FROM tracks d WHERE d.id<>t.id AND d.bytes=t.bytes AND d.title=t.title COLLATE NOCASE AND d.artist=t.artist COLLATE NOCASE)",
        _ => "",
    };
    from.push_str(condition);
    if view == "albums" {
        if let Ok((album, artist)) = serde_json::from_str::<(String,String)>(filter) {
            args.push(album);
            from.push_str(&format!(" AND {ALBUM_ARTIST}=? COLLATE NOCASE"));
            args.push(artist);
        } else {
            args.push(filter.to_owned());
        }
    } else if condition.contains('?') {
        args.push(filter.to_owned());
    }
    let order = match (view, sort) {
        ("history", _) => "h.played DESC",
        (_, "title") => "t.title COLLATE NOCASE",
        (_, "artist") => "t.artist COLLATE NOCASE,t.album COLLATE NOCASE,t.title COLLATE NOCASE",
        (_, "album") => "t.album COLLATE NOCASE,json_extract(t.data,'$.disc'),json_extract(t.data,'$.track'),t.title COLLATE NOCASE",
        (_, "duration") => "json_extract(t.data,'$.duration') DESC",
        _ => "t.added DESC,t.id DESC",
    };
    (from, args, order)
}

pub fn ids(conn: &Connection, view: &str, filter: &str, text: &str, sort: &str) -> Result<Vec<i64>> {
    let (from,args,order) = selection(view,filter,text,sort);
    let mut stmt = conn.prepare(&format!("SELECT t.id {from} ORDER BY {order},t.id"))?;
    let rows = stmt.query_map(rusqlite::params_from_iter(&args), |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn query(conn: &Connection, view: &str, filter: &str, text: &str, sort: &str, offset: u32) -> Result<Search> {
    page(conn,view,filter,text,sort,offset,false)
}

pub fn page(conn: &Connection, view: &str, filter: &str, text: &str, sort: &str, offset: u32, preview: bool) -> Result<Search> {
    let (from,args,order) = selection(view,filter,text,sort);
    let total = if preview && view != "songs" { 0 } else {
        conn.query_row(&format!("SELECT count(*) {from}"), rusqlite::params_from_iter(&args), |r| r.get(0))?
    };
    let limit = if preview && view != "favorites" { 4 } else { 150 };
    let mut stmt = conn.prepare(&format!("SELECT t.id,t.data {from} ORDER BY {order},t.id LIMIT {limit} OFFSET {offset}"))?;
    let rows = stmt.query_map(rusqlite::params_from_iter(&args), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let mut tracks: Vec<Track> = Vec::new();
    for row in rows {
        let (id, data) = row?;
        let item = decode(id, &data)?;
        if preview && view == "favorites" &&
            (item.artist.is_empty() || tracks.iter().any(|t| t.artist == item.artist)) { continue; }
        tracks.push(item);
        if preview && tracks.len() == 4 { break; }
    }
    Ok(Search { tracks, total })
}

pub fn groups(conn: &Connection, view: &str, limit: u32, offset: u32) -> Result<Vec<Group>> {
    let sql = if matches!(view, "albums" | "recent_albums") {
        let (condition, order) = if view == "recent_albums" {
            ("WHERE t.album <> ''", "max(t.added) DESC,max(t.id) DESC")
        } else {
            ("", "t.album COLLATE NOCASE,subtitle COLLATE NOCASE")
        };
        format!("SELECT t.album,count(*),min(t.id),{ALBUM_ARTIST} AS subtitle,json_array(t.album,{ALBUM_ARTIST})
            FROM tracks t {condition} GROUP BY t.album COLLATE NOCASE,{ALBUM_ARTIST} COLLATE NOCASE
            ORDER BY {order} LIMIT ? OFFSET ?")
    } else {
        let col = match view { "artists" => "artist", "genres" => "genre", "folders" => "folder", _ => return Ok(Vec::new()) };
        format!("SELECT {col},count(*),min(id),min(artist),{col} FROM tracks
            GROUP BY {col} COLLATE NOCASE ORDER BY {col} COLLATE NOCASE LIMIT ? OFFSET ?")
    };
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![limit.min(500),offset], |r| Ok(Group {
        name:r.get(0)?,count:r.get(1)?,id:r.get(2)?,subtitle:r.get(3)?,key:r.get(4)?
    }))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn artwork_override(conn: &Connection, id: i64) -> Result<Option<Vec<u8>>> {
    Ok(conn.query_row("SELECT image FROM artwork_overrides WHERE id=?", [id], |row| row.get(0)).optional()?)
}

pub fn set_artwork_override(conn: &Connection, id: i64, bytes: Option<&[u8]>) -> Result<()> {
    if let Some(bytes) = bytes {
        conn.execute("INSERT INTO artwork_overrides VALUES(?,?) ON CONFLICT(id) DO UPDATE SET image=excluded.image",
            params![id,bytes])?;
    } else {
        conn.execute("DELETE FROM artwork_overrides WHERE id=?", [id])?;
    }
    Ok(())
}

pub fn setting(conn: &Connection, key: &str) -> Result<serde_json::Value> {
    let value: Option<String> = conn.query_row("SELECT value FROM kv WHERE key=?", [key], |r| r.get(0)).optional()?;
    Ok(serde_json::from_str(value.as_deref().unwrap_or("null"))?)
}

pub fn put_setting(conn: &Connection, key: &str, value: &serde_json::Value) -> Result<()> {
    conn.execute("INSERT INTO kv(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![key,serde_json::to_string(value)?])?;
    Ok(())
}

pub fn session(conn: &Connection) -> Result<serde_json::Value> {
    let mut state = setting(conn,"session")?;
    if let (Some(state), serde_json::Value::Object(cursor)) = (state.as_object_mut(),setting(conn,"checkpoint")?) {
        for key in ["index","shuffle","repeat","position","id"] {
            if let Some(value) = cursor.get(key) { state.insert(key.to_owned(),value.clone()); }
        }
    }
    Ok(state)
}

pub fn save_session(conn: &mut Connection, value: &serde_json::Value) -> Result<()> {
    if value.get("items").is_none() { return put_setting(conn,"checkpoint",value); }
    // A checkpoint belongs only to the queue snapshot that preceded it.
    let tx = conn.transaction()?;
    put_setting(&tx,"session",value)?;
    tx.execute("DELETE FROM kv WHERE key='checkpoint'",[])?;
    tx.commit()?;
    Ok(())
}

#[derive(serde::Deserialize, Serialize)]
pub struct Tags {
    pub title: String, pub artist: String, pub album: String, pub album_artist: String, pub genre: String,
    pub year: String, pub track: u32, pub disc: u32,
}

impl Tags {
    fn apply(self, target: &mut Track) {
        target.title = self.title; target.artist = self.artist; target.album = self.album; target.album_artist = self.album_artist;
        target.genre = self.genre; target.year = self.year; target.track = self.track; target.disc = self.disc;
    }
}

pub fn edit(conn: &mut Connection, id: i64, tags: Tags) -> Result<()> {
    edit_with_artwork(conn, id, tags, None)
}

pub fn edit_with_artwork(conn: &mut Connection, id: i64, tags: Tags, artwork: Option<&[u8]>) -> Result<()> {
    let tx = conn.transaction()?;
    let mut item = track(&tx, id)?;
    tx.execute("INSERT INTO tag_overrides VALUES(?,?) ON CONFLICT(id) DO UPDATE SET data=excluded.data", params![id,serde_json::to_string(&tags)?])?;
    tags.apply(&mut item);
    tx.execute("UPDATE tracks SET title=?,artist=?,album=?,genre=?,data=? WHERE id=?",
        params![item.title,item.artist,item.album,item.genre,serde_json::to_string(&item)?,id])?;
    if let Some(bytes) = artwork { set_artwork_override(&tx, id, Some(bytes))?; }
    tx.commit()?;
    Ok(())
}

