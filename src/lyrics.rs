use crate::{decoder::{command, Decoder, Track}, database::Result};
use rusqlite::{Connection, OptionalExtension};
use std::path::Path;

pub fn read(conn: &Connection, decoder: &Decoder, track: &Track) -> Result<String> {
    if let Some(text) = conn.query_row("SELECT text FROM lyric_overrides WHERE id=?", [track.id], |row| row.get(0)).optional()? {
        return Ok(text);
    }
    for ext in ["lrc", "txt"] {
        let path = Path::new(&track.path).with_extension(ext);
        if path.metadata().is_ok_and(|m| m.len() < 500_000) {
            if let Ok(text) = std::fs::read_to_string(path) { return Ok(text); }
        }
    }
    let result = command(&decoder.ffprobe).args(["-v","error","-protocol_whitelist","file,pipe","-show_entries","format_tags:stream_tags","-of","json"])
        .arg(&track.path).output()?;
    let value: serde_json::Value = serde_json::from_slice(&result.stdout)?;
    let tagged = |item: &serde_json::Value| -> Option<String> {
        item["tags"].as_object()?.iter().find_map(|(key, val)| {
            matches!(key.to_lowercase().as_str(),"lyrics"|"unsyncedlyrics"|"syncedlyrics"|"unsynced lyrics"|"uslt")
                .then(|| val.as_str().unwrap_or_default().to_owned())
        })
    };
    Ok(tagged(&value["format"]).or_else(|| value["streams"].as_array()?.iter().find_map(tagged)).unwrap_or_default())
}

