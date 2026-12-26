use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, io::Read, path::{Path, PathBuf}, process::{Child, Command, Stdio}};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Track {
    pub id: i64,
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub year: String,
    pub track: u32,
    pub disc: u32,
    pub duration: f64,
    pub bitrate: u64,
    pub sample_rate: u32,
    pub bit_depth: u32,
    pub codec: String,
    pub artwork: bool,
    pub replay_gain: f32,
}

#[derive(Clone)]
pub struct Decoder {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}

pub fn executable(name: &str) -> String {
    #[cfg(target_os = "android")]
    return format!("lib{name}.so");
    #[cfg(not(target_os = "android"))]
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

pub fn command(path: &Path) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut child = Command::new(path);
        child.creation_flags(0x08000000);
        child
    }
    #[cfg(not(windows))]
    Command::new(path)
}

impl Decoder {
    pub fn at(dir: &Path) -> Self {
        Self { ffmpeg: dir.join(executable("ffmpeg")), ffprobe: dir.join(executable("ffprobe")) }
    }

    pub fn check(&self) -> Result<(), String> {
        for path in [&self.ffmpeg, &self.ffprobe] {
            let output = command(path).arg("-version").output().map_err(|e| format!("{}: {e}", path.display()))?;
            if !output.status.success() { return Err(format!("{} did not start", path.display())); }
        }
        Ok(())
    }

    pub fn probe(&self, path: &Path) -> Result<Track, String> {
        let invalid_audio = || format!("Unsupported or damaged file: {}", path.display());
        let result = command(&self.ffprobe).args(["-v", "error", "-protocol_whitelist", "file,pipe", "-show_streams", "-show_format", "-of", "json"])
            .arg(path).output().map_err(|e| format!("Decoder unavailable: {e}"))?;
        if !result.status.success() {
            return Err(invalid_audio());
        }
        let info: Value = serde_json::from_slice(&result.stdout).map_err(|e| e.to_string())?;
        let streams = info["streams"].as_array().ok_or("No audio stream")?;
        let audio = streams.iter().find(|s| s["codec_type"] == "audio").ok_or("No audio stream")?;
        let number = |value: &Value| value.as_u64().or_else(|| value.as_str()?.parse().ok()).unwrap_or(0);
        let codec = audio["codec_name"].as_str()
            .filter(|name| !matches!(*name, "" | "unknown" | "none"))
            .ok_or_else(invalid_audio)?;
        let sample_rate = u32::try_from(number(&audio["sample_rate"])).unwrap_or(0);
        // A demuxer can report a stream based on the extension without finding audio parameters.
        if sample_rate == 0 || number(&audio["channels"]) == 0 {
            return Err(invalid_audio());
        }
        let format = &info["format"];
        let mut tags = BTreeMap::new();
        for source in [&format["tags"], &audio["tags"]] {
            if let Some(values) = source.as_object() {
                for (key, value) in values {
                    if let Some(value) = value.as_str() { tags.insert(key.to_lowercase(), value); }
                }
            }
        }
        let tag = |key: &str| tags.get(key).copied().unwrap_or("");
        let title = match tag("title").trim() { "" => path.file_stem().and_then(|s| s.to_str()).unwrap_or("Untitled"), value => value };
        let duration = [audio, format].iter().find_map(|v| v["duration"].as_str()?.parse::<f64>().ok()).filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(0.0);
        let mut depth = number(&audio["bits_per_raw_sample"]);
        if depth == 0 { depth = number(&audio["bits_per_sample"]); }
        Ok(Track {
            id: 0, path: path.to_string_lossy().into_owned(), title: title.into(), artist: tag("artist").into(),
            album: tag("album").into(), album_artist: tag("album_artist").into(), genre: tag("genre").into(),
            year: tag("date").chars().take(4).collect(), track: tag("track").split('/').next().unwrap_or("").parse().unwrap_or(0),
            disc: tag("disc").split('/').next().unwrap_or("").parse().unwrap_or(0), duration,
            bitrate: if number(&audio["bit_rate"]) == 0 { number(&format["bit_rate"]) } else { number(&audio["bit_rate"]) },
            sample_rate,
            bit_depth: depth as u32, codec: codec.into(),
            artwork: streams.iter().any(|s| s["disposition"]["attached_pic"] == 1),
            replay_gain: tag("replaygain_track_gain").split_whitespace().next().and_then(|s| s.parse::<f32>().ok()).filter(|x| x.is_finite()).unwrap_or(0.0),
        })
    }

    pub fn pcm(&self, track: &Track, offset: f64, rate: u32, speed: f32) -> Result<Child, String> {
        let speed = speed.clamp(0.5, 2.0);
        let mut decode = command(&self.ffmpeg);
        decode.args(["-nostdin", "-v", "error", "-protocol_whitelist", "file,pipe", "-ss", &offset.to_string(), "-i"])
            .arg(&track.path).args(["-map", "0:a:0", "-vn"]);
        if (speed - 1.0).abs() > f32::EPSILON {
            decode.args(["-af", &format!("atempo={speed}")]);
        }
        decode.args(["-f", "f32le", "-ac", "2", "-ar", &rate.to_string(), "pipe:1"])
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())
    }

    pub fn artwork(&self, track: &Track) -> Result<Vec<u8>, String> {
        for name in ["cover.jpg", "cover.png", "folder.jpg", "folder.png", "front.jpg"] {
            let Some(folder) = Path::new(&track.path).parent() else { break; };
            let file = folder.join(name);
            if file.metadata().is_ok_and(|m| m.is_file() && m.len() <= 8_000_000) {
                if let Ok(bytes) = std::fs::read(file) { return Ok(bytes); }
            }
        }
        if !track.artwork { return Ok(Vec::new()); }
        self.decode_cover(Path::new(&track.path))
    }

    pub fn decode_cover(&self, path: &Path) -> Result<Vec<u8>, String> {
        let mut child = command(&self.ffmpeg).args(["-nostdin", "-v", "error", "-protocol_whitelist", "file,pipe", "-i"])
            .arg(path).args(["-map", "0:v:0", "-frames:v", "1", "-vf", "scale=768:768:force_original_aspect_ratio=decrease", "-f", "image2pipe", "-c:v", "mjpeg", "pipe:1"])
            .stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        let result = child.stdout.take().ok_or("Artwork pipe unavailable")?.take(4_000_001).read_to_end(&mut bytes);
        if bytes.len() > 4_000_000 || result.is_err() { let _ = child.kill(); }
        let success = child.wait().map_err(|e| e.to_string())?.success();
        if !success || bytes.len() > 4_000_000 { return Ok(Vec::new()); }
        Ok(bytes)
    }
}

