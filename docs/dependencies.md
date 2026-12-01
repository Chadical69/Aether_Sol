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

The application has no CDN, streaming account, or external service requirement. The Windows portable package uses the system WebView2 Runtime. The installer can provision WebView2 if it is missing. The AppImage targets the Ubuntu 22.04 generation and a compatible Linux desktop and sound setup.

## Codec coverage

The CI fixture suite targets MP3, 24-bit PCM WAV, FLAC, AAC, ALAC in M4A, Vorbis, Opus, WMA v2, 24-bit AIFF, WavPack, TTA, MP2, AC-3 and DTS. Passing GitHub Actions runs are the evidence for that matrix. FFmpeg also contains native APE and DSD decoding paths. Treat APE, DSF and DFF coverage as unverified for Aether until explicit fixtures pass. MIDI and tracker playback are outside the shipped source configuration. Codec recognition is based on content; any accepted file may still fail if it is damaged or its codec variant is unsupported.

## FFmpeg attribution

Aether uses the executables from [FFmpeg](https://ffmpeg.org/) under LGPL 2.1 or later, as independent subprocesses. GitHub Actions builds the pinned upstream archive using [the FFmpeg build script](../scripts/build-ffmpeg.sh) without optional GPL and nonfree components or auto-detected external codec libraries. The packages include FFmpeg's notices, LGPL text, and build flags. The corresponding unmodified FFmpeg source archive accompanies the CI artifacts and tagged releases. See [FFmpeg's licensing page](https://ffmpeg.org/legal.html) and review distribution obligations for the territories and codecs you intend to distribute.

## Home artwork

The project’s [home artwork](../ui/assets/hero.jpg) was created with the built-in ImageGen tool. The generation prompt was:

> Original editorial raster hero artwork for Aether, a premium desktop local music player. Wide 3:2 photograph-like cinematic fine art: sculptural wave of fine luminous copper and honey-gold fibers flowing over an obsidian black volcanic landscape, a quiet curve resembling vinyl grooves and a low horizon, restrained atmospheric film grain and soft warm highlights. The most detailed and brightest sweep is at right, the left half remains very dark and calm for separately rendered text. Sophisticated hi-fi album-cover photography, charcoal black and muted amber only. No letters, type, logos, people, mockups, UI or inset frames.

