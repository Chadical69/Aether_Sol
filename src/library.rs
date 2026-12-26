use crate::{database, decoder::Decoder};
use rusqlite::{params, OptionalExtension};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::mpsc, time::{Duration, UNIX_EPOCH}};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use walkdir::WalkDir;

pub fn candidate(path: &Path) -> bool {
    path.extension().and_then(|v| v.to_str()).is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(),
        "mp3" | "wav" | "flac" | "aac" | "m4a" | "mp4" | "alac" | "oga" | "ogg" | "opus" | "wma" | "aif" | "aiff" | "ape" | "wv" |
        "tta" | "mp2" | "ac3" | "eac3" | "dts" | "dsf" | "dff" | "mod" | "xm" | "it" | "s3m" | "caf" | "mka" | "au" | "amr" | "mpc"))
}

pub fn roots(conn: &rusqlite::Connection) -> database::Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT path FROM roots ORDER BY path")?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn stamp(meta: &std::fs::Metadata) -> std::io::Result<String> {
    Ok(meta.modified()?.duration_since(UNIX_EPOCH).map(|s| s.as_nanos()).unwrap_or(0).to_string())
}

fn roots_changed_while_closed(conn: &rusqlite::Connection) -> database::Result<HashSet<String>> {
    let mut known = conn.prepare("SELECT root,path,stamp FROM directory_stamps")?;
    let rows = known.query_map([], |r| Ok((r.get::<_, String>(0)?,r.get::<_, String>(1)?,r.get::<_, String>(2)?)))?;
    let mut changed = HashSet::new();
    for row in rows {
        let (root,path,old) = row?;
        if !changed.contains(&root) && !Path::new(&path).metadata().and_then(|m| stamp(&m)).is_ok_and(|now| now == old) {
            changed.insert(root);
        }
    }
    Ok(changed)
}

pub fn import(conn: &rusqlite::Connection, decoder: &Decoder, path: &Path, root: &str) -> database::Result<i64> {
    let path = path.canonicalize()?;
    #[cfg(windows)]
    let path = {
        let display = path.to_string_lossy();
        if let Some(unc) = display.strip_prefix("\\\\?\\UNC\\") {
            PathBuf::from(format!("\\\\{unc}"))
        } else {
            display.strip_prefix("\\\\?\\").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(display.as_ref()))
        }
    };
    let rendered = path.to_str().ok_or("Path is not representable as UTF-8")?;
    let meta = path.metadata()?;
    let stamp = stamp(&meta)?;
    let existing = conn.query_row("SELECT id,stamp,bytes,root FROM tracks WHERE path=?", [rendered],
        |r| Ok((r.get::<_, i64>(0)?,r.get::<_, String>(1)?,r.get::<_, u64>(2)?,r.get::<_, String>(3)?))).optional()?;
    if let Some((id, old, bytes, original_root)) = &existing {
        if *old == stamp && *bytes == meta.len() {
            if original_root.is_empty() && !root.is_empty() {
                conn.execute("UPDATE tracks SET root=? WHERE id=? AND EXISTS(SELECT 1 FROM roots WHERE path=?)",
                    params![root,id,root])?;
            }
            return Ok(*id);
        }
    }
    let item = decoder.probe(&path)?;
    let origin = if root.is_empty() { existing.as_ref().map(|v| v.3.as_str()).unwrap_or("") } else { root };
    let tx = conn.unchecked_transaction()?;
    if !origin.is_empty() && tx.query_row("SELECT 1 FROM roots WHERE path=?", [origin], |_| Ok(())).optional()?.is_none() {
        return Err("Music folder was removed".into());
    }
    if existing.is_none() && !origin.is_empty() {
        let moved = {
            let mut stmt = tx.prepare("SELECT id,path FROM tracks WHERE root=? AND stamp=? AND bytes=? AND title=? AND artist=?")?;
            let rows = stmt.query_map(params![origin,stamp,meta.len(),item.title,item.artist], |r| Ok((r.get::<_, i64>(0)?,r.get::<_, String>(1)?)))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?.into_iter().filter(|(_,old)| {
                Path::new(old).metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            }).collect::<Vec<_>>()
        };
        if let [(id, _)] = moved.as_slice() {
            tx.execute("UPDATE tracks SET path=? WHERE id=?",params![rendered,id])?;
        }
    }
    database::store(&tx, &item, origin, &stamp, meta.len())?;
    tx.commit()?;
    Ok(conn.query_row("SELECT id FROM tracks WHERE path=?", [rendered], |r| r.get(0))?)
}

pub fn scan(conn: &mut rusqlite::Connection, decoder: &Decoder, root: &str) -> database::Result<(u32, u32)> {
    let path = Path::new(root);
    if !path.is_dir() { return Err(format!("Music folder is unavailable: {root}").into()); }
    let mut seen = HashSet::new();
    let mut directory_stamps = Vec::new();
    let mut failed = 0;
    let mut complete = true;
    for entry in WalkDir::new(path).follow_links(false) {
        let entry = match entry { Ok(entry) => entry, Err(_) => { complete = false; failed += 1; continue; } };
        if entry.file_type().is_dir() {
            if let (Some(path),Ok(saved)) = (entry.path().to_str(),entry.path().metadata().and_then(|m| stamp(&m))) {
                directory_stamps.push((path.to_owned(),saved));
            }
        }
        if !entry.file_type().is_file() || !candidate(entry.path()) { continue; }
        match import(conn, decoder, entry.path(), root) {
            Ok(id) => { seen.insert(id); }
            Err(_) => { complete = false; failed += 1; }
        }
    }
    let tx = conn.transaction()?;
    if tx.query_row("SELECT 1 FROM roots WHERE path=?", [root], |_| Ok(())).optional()?.is_some() {
        tx.execute("DELETE FROM directory_stamps WHERE root=?", [root])?;
        let mut insert = tx.prepare("INSERT INTO directory_stamps VALUES(?,?,?)")?;
        for (path,stamp) in directory_stamps {
            insert.execute(params![root,path,stamp])?;
        }
    }
    {
        let mut query = tx.prepare("SELECT id FROM tracks WHERE root=? AND id>? ORDER BY id LIMIT 1024")?;
        let mut path = tx.prepare("SELECT path FROM tracks WHERE id=?")?;
        let mut delete = tx.prepare("DELETE FROM tracks WHERE id=?")?;
        let mut last = i64::MIN;
        loop {
            let mut rows = query.query(params![root,last])?;
            let mut missing = Vec::new();
            let previous = last;
            while let Some(row) = rows.next()? {
                last = row.get(0)?;
                if !seen.contains(&last) { missing.push(last); }
            }
            if last == previous { break; }
            drop(rows);
            for id in missing {
                if !complete {
                    let file: String = path.query_row([id],|r| r.get(0))?;
                    if !Path::new(&file).metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) { continue; }
                }
                delete.execute([id])?;
            }
        }
    }
    tx.commit()?;
    Ok((seen.len() as u32, failed))
}

pub enum Request { Refresh(Option<String>), Changed(Vec<PathBuf>) }

pub fn start(db: PathBuf, decoder: Decoder, emit: impl Fn(String) + Send + 'static) -> mpsc::Sender<Request> {
    start_with_status(db, decoder, move |message, _| emit(message))
}

pub fn start_with_status(db: PathBuf, decoder: Decoder, emit: impl Fn(String, &'static str) + Send + 'static) -> mpsc::Sender<Request> {
    let (tx, rx) = mpsc::channel();
    let events = tx.clone();
    std::thread::spawn(move || {
        let mut conn = match database::connect(&db) { Ok(conn) => conn, Err(e) => { emit(e.to_string(), "Scanner database unavailable"); return; } };
        let mut offline_changes = roots_changed_while_closed(&conn).unwrap_or_default();
        if let Ok(mut stmt) = conn.prepare("SELECT path FROM roots WHERE NOT EXISTS(SELECT 1 FROM directory_stamps WHERE root=roots.path)") {
            if let Ok(rows) = stmt.query_map([], |row| row.get::<_,String>(0)) {
                offline_changes.extend(rows.filter_map(Result::ok));
            }
        }
        let mut watcher: Option<RecommendedWatcher> = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            if let Ok(event) = event {
                if event.kind.is_create() || event.kind.is_modify() || event.kind.is_remove() || event.need_rescan() {
                    let _ = events.send(Request::Changed(event.paths));
                }
            }
        }).map_err(|e| emit(format!("Folder watching unavailable: {e}"), "Folder watching unavailable")).ok();
        let mut watched = HashMap::new();
        loop {
            let current = roots(&conn).unwrap_or_default();
            if let Some(watcher) = &mut watcher {
                watched.retain(|path: &String, present: &mut bool| {
                    if current.contains(path) && *present { return true; }
                    let _ = watcher.unwatch(Path::new(path));
                    false
                });
                for root in &current {
                    if !watched.contains_key(root) {
                        let success = watcher.watch(Path::new(root), RecursiveMode::Recursive).is_ok();
                        watched.insert(root.clone(), success);
                    }
                }
            }
            let request = if let Some(root) = offline_changes.iter().next().cloned() {
                offline_changes.remove(&root);
                Request::Refresh(Some(root))
            } else {
                match rx.recv() { Ok(request) => request, Err(_) => break }
            };
            let mut pending = HashSet::new();
            let mut collect = |request| match request {
                Request::Refresh(Some(path)) => { pending.insert(path); }
                Request::Refresh(None) => pending.extend(roots(&conn).unwrap_or_default()),
                Request::Changed(paths) => pending.extend(current.iter().filter(|root| paths.is_empty() || paths.iter().any(|p| p.starts_with(root.as_str()))).cloned()),
            };
            collect(request);
            for _ in 0..128 {
                match rx.recv_timeout(Duration::from_millis(400)) { Ok(request) => collect(request), Err(_) => break }
            }
            for root in pending {
                if !roots(&conn).unwrap_or_default().contains(&root) { continue; }
                emit(format!("Scanning {root}"), "Scan started");
                let (message, status) = match scan(&mut conn, &decoder, &root) {
                    Ok((n, skipped)) => (format!("{n} tracks indexed · {skipped} skipped"), "Scan completed"),
                    Err(error) => (error.to_string(), "Scan failed"),
                };
                if !roots(&conn).unwrap_or_default().contains(&root) {
                    let _ = conn.execute("DELETE FROM tracks WHERE root=?", [&root]);
                }
                emit(message, status);
            }
        }
    });
    tx
}

