use crate::{database::{self, Result}, decoder::Track};
use rusqlite::{params, Connection};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
pub struct Playlist { pub id: i64, pub name: String, pub rule: Option<String>, pub count: u32 }

pub fn list(conn: &Connection) -> Result<Vec<Playlist>> {
    let mut stmt = conn.prepare("SELECT id,name,rule,(SELECT count(*) FROM playlist_tracks WHERE playlist=p.id) FROM playlists p ORDER BY name COLLATE NOCASE")?;
    let rows = stmt.query_map([], |r| Ok(Playlist { id:r.get(0)?,name:r.get(1)?,rule:r.get(2)?,count:r.get(3)? }))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn create(conn: &Connection, name: &str, rule: Option<&str>) -> Result<i64> {
    if name.trim().is_empty() { return Err("Enter a playlist name".into()); }
    conn.execute("INSERT INTO playlists(name,rule) VALUES(?,?)", params![name.trim(),rule.filter(|r| !r.trim().is_empty())])?;
    Ok(conn.last_insert_rowid())
}

pub fn replace(conn: &mut Connection, id: i64, ids: &[i64]) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM playlist_tracks WHERE playlist=?", [id])?;
    for (position, track) in ids.iter().enumerate() {
        tx.execute("INSERT INTO playlist_tracks VALUES(?,?,?)", params![id,position,track])?;
    }
    tx.commit()?;
    Ok(())
}

pub fn append(conn: &Connection, id: i64, track: i64) -> Result<()> {
    conn.execute("INSERT INTO playlist_tracks SELECT ?,coalesce(max(position)+1,0),? FROM playlist_tracks WHERE playlist=?", params![id,track,id])?;
    Ok(())
}

pub fn ids(conn: &Connection, id: i64) -> Result<Vec<i64>> {
    let rule: Option<String> = conn.query_row("SELECT rule FROM playlists WHERE id=?", [id], |r| r.get(0))?;
    if let Some(rule) = rule {
        return database::ids(conn,"songs","",&rule,"album");
    }
    let mut stmt = conn.prepare("SELECT track FROM playlist_tracks WHERE playlist=? ORDER BY position")?;
    let rows = stmt.query_map([id], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn move_or_remove(conn: &mut Connection, id: i64, from: usize, to: Option<usize>) -> Result<()> {
    let tx = conn.transaction()?;
    let rule: Option<String> = tx.query_row("SELECT rule FROM playlists WHERE id=?",[id],|r| r.get(0))?;
    if rule.is_some() { return Err("Smart playlists are populated by their search rule".into()); }
    let target = to.unwrap_or(from);
    let count = from.abs_diff(target).checked_add(1).ok_or("Invalid playlist position")?;
    // Deleting a library track can leave gaps in the stored positions.
    let entries = {
        let mut stmt = tx.prepare("SELECT position,track FROM playlist_tracks WHERE playlist=? ORDER BY position LIMIT ? OFFSET ?")?;
        let rows = stmt.query_map(params![id,count,from.min(target)], |r| Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    if entries.len() != count { return Err("Playlist order has changed. Reload and try again.".into()); }
    if to.is_none() {
        tx.execute("DELETE FROM playlist_tracks WHERE playlist=? AND position=?",params![id,entries[0].0])?;
    } else if from != target {
        let mut update = tx.prepare("UPDATE playlist_tracks SET track=? WHERE playlist=? AND position=?")?;
        let shift = if from < target { 1 } else { count - 1 };
        for (i, (position,_)) in entries.iter().enumerate() {
            update.execute(params![entries[(i+shift)%count].1,id,position])?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub fn tracks(conn: &Connection, id: i64, filter: &str, offset: u32) -> Result<database::Search> {
    let rule: Option<String> = conn.query_row("SELECT rule FROM playlists WHERE id=?", [id], |r| r.get(0))?;
    if let Some(rule) = rule {
        return database::query(conn, "songs", "", &format!("{rule} {filter}"), "album", offset);
    }
    let phrase = database::phrase(filter);
    let from = "FROM playlist_tracks p JOIN tracks t ON t.id=p.track WHERE p.playlist=?1 AND (?2='' OR p.track IN (SELECT rowid FROM search_index WHERE search_index MATCH ?3))";
    let search = if phrase.is_empty() { "\"aether-placeholder\"" } else { &phrase };
    let total = conn.query_row(&format!("SELECT count(*) {from}"), params![id,phrase,search], |row| row.get(0))?;
    let mut stmt = conn.prepare(&format!("SELECT p.track,t.data {from} ORDER BY p.position LIMIT 150 OFFSET ?4"))?;
    let mut rows = stmt.query(params![id,phrase,search,offset])?;
    let mut tracks: Vec<Track> = Vec::new();
    while let Some(row) = rows.next()? { tracks.push(database::decode(row.get(0)?,&row.get::<_,String>(1)?)?); }
    Ok(database::Search { tracks,total })
}

pub fn paths<'a>(text: &'a str, parent: &'a Path) -> impl Iterator<Item=PathBuf> + 'a {
    text.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#') && !line.contains("://"))
        .map(|line| parent.join(line))
}

// A picked Android playlist has no filesystem access to its original siblings.
pub fn indexed_paths(conn: &Connection, text: &str) -> Result<Vec<i64>> {
    use std::collections::HashMap;
    let mut index = HashMap::new();
    let mut stmt = conn.prepare("SELECT id,path FROM tracks")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let path: String = row.get(1)?;
        let id: i64 = row.get(0)?;
        for (start,_) in path.match_indices('/') {
            index.entry(path[start+1..].to_owned()).and_modify(|v| *v = None).or_insert(Some(id));
        }
    }
    Ok(paths(text,Path::new("")).filter_map(|p| {
        let key = p.to_string_lossy().replace('\\',"/");
        if key.len() > 4096 { return None; }
        let mut part = key.trim_start_matches('/');
        loop {
            if let Some(id) = index.get(part) { return *id; }
            part = part.split_once('/')?.1;
        }
    }).collect())
}

pub fn export(conn: &Connection, id: i64, dest: &Path) -> Result<()> {
    use std::io::Write;
    let mut out = std::io::BufWriter::new(std::fs::File::create(dest)?);
    writeln!(out, "#EXTM3U")?;
    let mut offset = 0;
    loop {
        let rows = tracks(conn,id,"",offset)?;
        for track in &rows.tracks {
            let label = format!("{} - {}", track.artist, track.title).replace(['\r','\n'], " ");
            if track.path.contains(['\r','\n']) { continue; }
            writeln!(out, "#EXTINF:{},{}\n{}", track.duration.round() as u64, label, track.path)?;
        }
        offset += rows.tracks.len() as u32;
        if u64::from(offset) >= rows.total || rows.tracks.is_empty() { break; }
    }
    out.flush()?;
    Ok(())
}

