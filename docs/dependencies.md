# Dependencies and codec coverage

| Component | Role |
| --- | --- |
| Rust, Cargo and Clippy | Installed on GitHub-hosted runners |
| Tauri 2 | WebView2 on Windows, WebKitGTK 4.1 on Linux, and WKWebView on macOS |
| CPAL and rtrb | Native output and bounded audio buffering |
| SQLite via rusqlite | Library, FTS5 search, queue, preferences, playlists, and overrides |
| FFmpeg and FFprobe | Local codec detection, decoding, audio rate conversion and metadata |
| notify, walkdir and rfd | File watching, recursive traversal, and native file dialogs |
| Souvlaki and Tauri global shortcuts | Desktop transport actions and configurable platform registration support |
| reqwest with Rustls | HTTPS requests for optional MusicBrainz metadata, Cover Art Archive and [LRCLIB lyrics](https://lrclib.net/docs) |

Local playback and indexing work offline. Optional metadata lookup uses [MusicBrainz](https://musicbrainz.org/doc/MusicBrainz_API) and the [Cover Art Archive](https://musicbrainz.org/doc/Cover_Art_Archive/API), and starts from the track actions menu after the user enables it. The Windows portable package uses the system WebView2 Runtime. The installer can provision WebView2 if it is missing. The AppImage targets the Ubuntu 22.04 generation and a compatible Linux desktop and sound setup.

## Codec coverage

The bundled Windows FFmpeg 8.1.1 decoded generated fixtures for MP3, 24-bit PCM WAV, FLAC, AAC, AAC in M4A, ALAC in M4A, Vorbis, Opus, WMA v2, 24-bit AIFF, WavPack, TTA, MP2, AC-3, DTS, DSF and DFF. The Rust test suite covers those codec families. DSF and DFF go through PCM conversion. FFmpeg reports APE decoding capability. A fixture-based APE check remains open. MIDI and tracker playback require additional decoder support. Codec recognition is based on content, and damaged files and unsupported variants can still produce a playback error.

## FFmpeg attribution

Aether uses the executables from [FFmpeg](https://ffmpeg.org/) under LGPL 2.1 or later, as independent subprocesses. GitHub Actions builds the pinned upstream archive using [the FFmpeg build script](../scripts/build-ffmpeg.sh) without optional GPL and nonfree components or auto-detected external codec libraries. The packages include FFmpeg's notices, LGPL text, and build flags. The corresponding unmodified FFmpeg source archive accompanies the CI artifacts and tagged releases. See [FFmpeg's licensing page](https://ffmpeg.org/legal.html) and review distribution obligations for the territories and codecs you intend to distribute.

## Home artwork

The project’s [home artwork](../ui/assets/hero.jpg) was created with the built-in ImageGen tool. The generation prompt was:

> Original editorial raster hero artwork for Aether, a premium desktop local music player. Wide 3:2 photograph-like cinematic fine art: sculptural wave of fine luminous copper and honey-gold fibers flowing over an obsidian black volcanic landscape, a quiet curve resembling vinyl grooves and a low horizon, restrained atmospheric film grain and soft warm highlights. The most detailed and brightest sweep is at right, the left half remains very dark and calm for separately rendered text. Sophisticated hi-fi album-cover photography, charcoal black and muted amber only. No letters, type, logos, people, mockups, UI or inset frames.

