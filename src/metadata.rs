use crate::decoder::Track;
use reqwest::{blocking::{Client, Response}, redirect::Policy, StatusCode};
use serde::Serialize;
use serde_json::Value;
use std::{io::Read, sync::Mutex, time::{Duration, Instant}};

static LAST_SEARCH: Mutex<Option<Instant>> = Mutex::new(None);

#[derive(Serialize)]
pub struct Match {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub year: String,
    pub release: String,
}

fn client(redirect: Policy) -> Result<Client, String> {
    Client::builder()
        .https_only(true)
        .redirect(redirect)
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .user_agent(concat!("Aether/", env!("CARGO_PKG_VERSION"), " (https://github.com/Chadical69/Aether_Sol)"))
        .build().map_err(|error| error.to_string())
}

fn read(response: Response, limit: u64) -> Result<Vec<u8>, String> {
    let response = response.error_for_status().map_err(|error| error.to_string())?;
    let mut result = Vec::new();
    response.take(limit + 1).read_to_end(&mut result).map_err(|error| error.to_string())?;
    if result.len() as u64 > limit { return Err("The provider returned more data than expected".into()); }
    Ok(result)
}

#[derive(Serialize)]
pub struct LyricMatch {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
    pub lyrics: String,
}

fn lyric_match(item: &Value) -> Option<LyricMatch> {
    let lyrics = ["syncedLyrics","plainLyrics"].into_iter()
        .map(|key| text(item,key).trim()).find(|s| !s.is_empty() && s.len() <= 500_000)?;
    Some(LyricMatch {
        title: text(item,"trackName").to_owned(),
        artist: text(item,"artistName").to_owned(),
        album: text(item,"albumName").to_owned(),
        duration: item["duration"].as_f64().unwrap_or_default(),
        lyrics: lyrics.to_owned(),
    })
}

pub fn find_lyrics(track: &Track) -> Result<Vec<LyricMatch>, String> {
    let mut query = vec![("track_name",track.title.trim())];
    if !track.artist.trim().is_empty() { query.push(("artist_name",track.artist.trim())); }
    let response = client(Policy::none())?.get("https://lrclib.net/api/search").query(&query)
        .send().map_err(|_| "Could not reach LRCLIB. Check your connection.")?;
    if response.status() == StatusCode::TOO_MANY_REQUESTS { return Err("LRCLIB is busy. Try again later.".into()); }
    let items: Vec<Value> = serde_json::from_slice(&read(response, 2_000_000)?)
        .map_err(|_| "Invalid response from LRCLIB")?;
    let mut matches: Vec<_> = items.iter().filter_map(lyric_match).collect();
    matches.sort_by(|a,b| (a.duration-track.duration).abs().total_cmp(&(b.duration-track.duration).abs()));
    matches.truncate(12);
    Ok(matches)
}

fn quoted(value: &str) -> String {
    let escaped = value.trim().chars().take(160).flat_map(|character| {
        ['\\', character].into_iter().skip(usize::from(!matches!(character, '"' | '\\')))
    }).collect::<String>();
    format!("\"{escaped}\"")
}

fn text<'a>(entry: &'a Value, key: &str) -> &'a str {
    entry[key].as_str().unwrap_or("")
}

fn matches(body: &Value) -> Vec<Match> {
    let mut results = Vec::new();
    for recording in body["recordings"].as_array().into_iter().flatten() {
        let title = text(recording, "title");
        if title.is_empty() { continue; }
        let artist = recording["artist-credit"].as_array().into_iter().flatten().map(|credit| {
            format!("{}{}", text(credit, "name"), text(credit, "joinphrase"))
        }).collect::<String>();
        for release in recording["releases"].as_array().into_iter().flatten().take(3) {
            let id = text(release, "id");
            if !release_id(id) || results.iter().any(|other: &Match| {
                other.release == id && other.title == title && other.artist == artist
            }) { continue; }
            results.push(Match {
                title: title.to_owned(),
                artist: artist.clone(),
                album: text(release, "title").to_owned(),
                year: text(release, "date").chars().take(4).collect(),
                release: id.to_owned(),
            });
            if results.len() >= 12 { return results; }
        }
    }
    results
}

pub fn search(track: &Track) -> Result<Vec<Match>, String> {
    let client = client(Policy::none())?;
    let mut query = format!("recording:{}",quoted(&track.title));
    if !track.artist.trim().is_empty() {
        query.push_str(&format!(" AND artist:{}",quoted(&track.artist)));
    }
    let response = {
        let mut last = LAST_SEARCH.lock().map_err(|_| "MusicBrainz search is unavailable")?;
        if let Some(previous) = *last {
            std::thread::sleep(Duration::from_secs(1).saturating_sub(previous.elapsed()));
        }
        *last = Some(Instant::now());
        client.get("https://musicbrainz.org/ws/2/recording/")
            .query(&[("query",query.as_str()),("fmt","json"),("limit","8")])
            .send().map_err(|error| format!("MusicBrainz request failed. {error}"))?
    };
    let bytes = read(response,1_500_000)?;
    let body: Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    Ok(matches(&body))
}

fn release_id(value: &str) -> bool {
    value.len() == 36 && value.bytes().enumerate().all(|(index, byte)| {
        if matches!(index,8 | 13 | 18 | 23) { byte == b'-' } else { byte.is_ascii_hexdigit() }
    })
}

pub fn cover(release: &str) -> Result<Vec<u8>, String> {
    if !release_id(release) { return Err("Invalid MusicBrainz release ID".into()); }
    let redirects = Policy::custom(|attempt| {
        let host = attempt.url().host_str().unwrap_or("");
        if attempt.previous().len() < 5 && attempt.url().scheme() == "https" &&
            (host == "coverartarchive.org" || host == "archive.org" || host.ends_with(".archive.org")) {
            attempt.follow()
        } else {
            attempt.stop()
        }
    });
    let response = client(redirects)?.get(format!("https://coverartarchive.org/release/{release}/front-500"))
        .send().map_err(|error| format!("Cover Art Archive request failed. {error}"))?;
    if response.status() == StatusCode::NOT_FOUND { return Err("No front cover is available for this release".into()); }
    if response.status().is_redirection() { return Err("The cover service returned an unavailable image location".into()); }
    read(response,4_000_000)
}

pub fn autoeq_file(path: Option<[String; 3]>) -> Result<String, String> {
    let mut url = reqwest::Url::parse("https://raw.githubusercontent.com/jaakkopasanen/AutoEq/master/results")
        .map_err(|error| error.to_string())?;
    let limit = {
        let mut segments = url.path_segments_mut().map_err(|()| "Invalid AutoEq endpoint")?;
        if let Some(path) = path {
            if path.iter().any(|part| part.is_empty() || part.len() > 512 || matches!(part.as_str(), "." | "..")
                || part.chars().any(|c| c == '/' || c == '\\' || c.is_control())) {
                return Err("Invalid AutoEq profile path".into());
            }
            let file = format!("{} ParametricEQ.txt", path[2]);
            segments.extend(&path).push(&file);
            64_000
        } else {
            segments.push("INDEX.md");
            2_500_000
        }
    };
    let response = client(Policy::none())?.get(url).send().map_err(|error| format!("AutoEq request failed. {error}"))?;
    if response.status() == StatusCode::NOT_FOUND { return Err("This AutoEq profile is unavailable".into()); }
    let bytes = read(response,limit)?;
    String::from_utf8(bytes).map_err(|_| "AutoEq returned an invalid text file".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lyrics_prefer_timestamps_and_skip_empty_results() {
        let mut item = json!({"syncedLyrics":"[00:01]hello","plainLyrics":"hello"});
        assert_eq!(lyric_match(&item).unwrap().lyrics,"[00:01]hello");
        item["syncedLyrics"] = json!(" ");
        assert_eq!(lyric_match(&item).unwrap().lyrics,"hello");
        assert!(lyric_match(&json!({"instrumental":true})).is_none());
    }

    #[test]
    fn extracts_unique_releases_and_validates_ids() {
        let id = "76df3287-6cda-33eb-8e9a-044b5e15ffdd";
        let credits = json!([{"name":"First","joinphrase":" & "},{"name":"Second"}]);
        let release = json!({"id":id,"title":"Record","date":"2023-01-31"});
        let results = matches(&json!({"recordings":[{"title":"Song","artist-credit":credits,
            "releases":[release.clone(),release,{"id":"../invalid"}]}]}));
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].artist,"First & Second");
        assert_eq!(results[0].year,"2023");
        assert!(!release_id("76df3287-acda_33eb-8e9a-044b5e15ffdd"));
        assert_eq!(quoted("A \"live\""),"\"A \\\"live\\\"\"");
    }
}
