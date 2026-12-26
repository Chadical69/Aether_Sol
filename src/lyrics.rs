use crate::{decoder::{command, Decoder, Track}, database::Result};
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use std::path::Path;

pub fn save(conn: &Connection, id: i64, text: &str) -> Result<()> {
    conn.execute("INSERT INTO lyric_overrides VALUES(?,?) ON CONFLICT(id) DO UPDATE SET text=excluded.text",rusqlite::params![id,text])?;
    Ok(())
}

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
    let value: Value = serde_json::from_slice(&result.stdout)?;
    Ok(embedded_lyrics(&value).unwrap_or_default().to_owned())
}

fn has_timestamps(text: &str) -> bool {
    text.lines().any(|line| {
        let Some((stamp, _)) = line.trim_start().strip_prefix('[').and_then(|line| line.split_once(']')) else {
            return false;
        };
        let Some((minutes, seconds)) = stamp.split_once(':') else { return false; };
        let (seconds, fraction) = seconds.split_once(['.', ':']).unwrap_or((seconds,"0"));
        [minutes,seconds,fraction].iter().all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    })
}

fn embedded_lyrics(value: &Value) -> Option<&str> {
    let sources = std::iter::once(&value["format"]).chain(value["streams"].as_array().into_iter().flatten());
    let mut fallback = None;
    for source in sources {
        for (key, value) in source["tags"].as_object().into_iter().flatten() {
            if !matches!(key.to_ascii_lowercase().as_str(),
                "lyrics"|"unsyncedlyrics"|"syncedlyrics"|"unsynced lyrics"|"synced lyrics"|"uslt") {
                continue;
            }
            let Some(text) = value.as_str().filter(|text| !text.trim().is_empty()) else { continue; };
            if has_timestamps(text) { return Some(text); }
            fallback.get_or_insert(text);
        }
    }
    fallback
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn embedded_timed_copy_beats_plain_lyrics_across_metadata_sources() {
        let timed = "[ar:Test]\n[00:02.50]First line\n[00:06]<00:06.00>Second line";
        let both = json!({"format":{"tags":{"LYRICS":"Plain copy","SYNCEDLYRICS":timed}}});
        assert_eq!(embedded_lyrics(&both),Some(timed));

        let stream = json!({"format":{"tags":{"LYRICS":"Plain copy"}},
            "streams":[{"tags":{"lyrics":timed}}]});
        assert_eq!(embedded_lyrics(&stream),Some(timed));

        let plain = json!({"format":{"tags":{"lyrics":"[Verse: Chorus]\nPlain copy","syncedlyrics":"  "}}});
        assert_eq!(embedded_lyrics(&plain),Some("[Verse: Chorus]\nPlain copy"));
    }
}

