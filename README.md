# Aether

> **Windows GPUI preview** - Use the [native Windows build guide](gpui/README.md) and [GPUI workflow](.github/workflows/gpui-windows.yml) on this branch. The following documentation covers the original Tauri app.

Aether is an offline-first desktop music player for local collections. Browse an artwork-led library, build playlists, and listen through a native Rust audio engine in a Tauri desktop app. The 1.0.0 source includes synchronized lyrics, a lyrics mini-player, fullscreen listening mode, equalizer, and optional Hi-Res audio output detection.

## Features

- Index music folders or open individual audio files. Search by title, artist, album, genre, or path.
- Browse recently played and added tracks, albums, artists, genres, folders, and favorites.
- Build manual and smart playlists, import and export M3U/M3U8, and reorder tracks by drag and drop or keyboard.
- Use a persistent playback queue with shuffle, repeat, crossfade, seek, volume, and playback speed controls.
- Follow synced LRC or enhanced LRC lyrics, seek by line, and read plain, embedded, or sidecar text. Search LRCLIB after confirmation, preview matches, and save a selected lyric locally for offline use.
- Open a compact lyrics mini-player or an immersive fullscreen player with album art, color sampled from the cover, a music-reactive glow, and auto-hiding playback controls.
- Import Equalizer APO presets, adjust a ten-band equalizer, and search or download AutoEq headphone profiles.
- Select output devices and sample rates exposed by the system audio driver. Show a Hi-Res capability label for driver-reported formats of at least 24 bits and 88.2 kHz.
- Choose Midnight, Aurora, AMOLED, or Light appearance, with custom accents where supported.
- Use supported system media controls and global keyboard shortcuts.

Local playback, library search, playlists, and saved preferences work offline. MusicBrainz metadata lookup, Cover Art Archive images, LRCLIB lyrics, and AutoEq downloads use the network when requested.

## Audio and formats

The player uses Rust and CPAL for shared-mode PCM audio output, SQLite for the library, and bundled FFmpeg and FFprobe tools for audio decoding. Tested Windows fixtures include MP3, WAV, FLAC, AAC, M4A, ALAC, Vorbis, Opus, WMA, AIFF, WavPack, TTA, MP2, AC-3, DTS, DSF, and DFF. Format coverage depends on the bundled FFmpeg build. MIDI and tracker playback are not supported.

Hi-Res indicates that the operating system's audio driver reports a 24-bit-or-higher format at 88.2 kHz or above. This describes driver capabilities, not independently measured hardware output. Aether uses shared audio, stereo PCM, and rate conversion where needed. Bit-perfect and native DSD output and exclusive device access are outside the current scope.

## Install a build

GitHub Actions builds packages for Windows x64, Ubuntu x64, and Apple Silicon macOS. Open a successful workflow run under **Actions → Windows, Linux and macOS CI** and download the artifact for your operating system. Tagged releases run a separate matrix and publish the verified packages with checksums and the FFmpeg source archive.

- Windows provides an installer and portable ZIP. Keep the portable `codec` folder adjacent to `Aether.exe`.
- Ubuntu provides an AppImage. Mark it executable before launch.
- Apple Silicon macOS provides an application ZIP. Move the extracted app to Applications. macOS may ask you to approve an ad-hoc-signed build.

Windows builds are unsigned when certificate secrets are not configured. On an initial CI build without a `Cargo.lock`, download the lockfile artifact and commit it before later locked builds.

## Build locally

Install Rust 1.95, Node.js, your operating system's Tauri prerequisites, and FFmpeg 8.1.1. Windows development requires the x64 MSVC toolchain, Visual Studio Build Tools with **Desktop development with C++**, and WebView2. See the [dependency notes](docs/dependencies.md) and [reusable CI workflow](.github/workflows/platform.yml).

Place `ffmpeg` and `ffprobe` in `vendor/runtime/` with their notices. `scripts/build-ffmpeg.sh` builds the pinned tools under Bash. Windows developers can use the runtime from a portable package instead.

Example Windows commands from the project root:

```powershell
$env:AETHER_CODEC_DIR = (Resolve-Path vendor/runtime).Path
cargo generate-lockfile # Only when a fresh checkout has no Cargo.lock
cargo test --locked --release
node --test tests/queue.test.mjs tests/visualizer.test.mjs tests/lyrics-eq.test.mjs
npx --yes --package '@tauri-apps/cli@2.9.6' tauri build --target x86_64-pc-windows-msvc --bundles nsis -- --locked
```

The installer is under `target/x86_64-pc-windows-msvc/release/bundle/nsis/`. The Windows packaging script creates and smoke-tests a portable ZIP. Use the platform build targets in CI for Linux and macOS.

## First use

Select **Add music** to index folders, or open and drop individual files. Search the library and use track actions to queue songs or add them to playlists. Set themes, audio output, and playback preferences in **Settings**.

Open **Now Playing → Lyrics → Download lyrics** when a track has no lyrics. Aether asks before searching LRCLIB with the title and artist. Preview the matches and save a selection to its local database. This leaves the audio file unchanged.

In **Settings → Audio output**, connect the DAC and select **Refresh devices** to see rates and formats exposed by its driver. Choose a listed sample rate. Aether reports the active output stream during playback.

## GitHub repository About

Suggested description

> Offline-first desktop music player for local libraries, with synchronized lyrics, playlists, equalizer, and immersive fullscreen playback.

Suggested website: leave blank until a project homepage is published.

Suggested topics: `music-player` `desktop-audio` `tauri` `rust` `offline-first` `lyrics` `equalizer`

## Documentation

- [Architecture and scope](docs/architecture.md)
- [Dependencies and codec coverage](docs/dependencies.md)
- [CI and releases](docs/releases.md)
- [Validation and performance](docs/performance.md)
- [MIT License](LICENSE)

The packaged FFmpeg tools are licensed under LGPL 2.1 or later. Release archives include license information and the corresponding FFmpeg source archive. See the [dependency notes](docs/dependencies.md).
