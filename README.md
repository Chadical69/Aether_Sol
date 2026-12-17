# Aether

Aether is an offline-first desktop player for local audio collections. The 0.2.0 source revision includes an artwork-led home screen, a full Now Playing view, SQLite library search, playlists, lyrics, a 10-band equalizer and optional MusicBrainz lookup.

Rust separates the playback worker and CPAL audio callback from the Tauri 2 desktop shell. Tauri uses the operating system’s web view and renders bundled HTML, CSS and JavaScript. SQLite and FTS5 support indexed local search. The player uses the same bundled FFmpeg decoder path for its supported formats.

The 0.2.0 source requires a new native build. The available Windows installer and portable package dated to source commit `46f8bc6` contain version 0.1.0.

## Upload and get a build

1. Extract the source archive and put the contents of the `Aether` folder at the root of a GitHub repository. Include the hidden `.github` directory and dotfiles. Set the repository's default branch to `main`.
2. Open **Actions → Windows, Linux and macOS CI**. A push to `main` starts it automatically. You can also use **Run workflow**.
3. Open a successful run and scroll to **Artifacts**. Download the artifact for your operating system and extract GitHub's outer archive. If this is the repository's first build, retain the separately uploaded **Cargo-Lock** artifact and check its `Cargo.lock` into the repository for subsequent builds.
4. On Windows 11, either run the setup executable or extract the portable ZIP and run `Aether.exe` with the adjacent `codec` folder. On Linux, mark the AppImage executable and run it. On Apple Silicon, extract the macOS ZIP and move `Aether.app` to Applications. macOS may ask you to approve an ad-hoc-signed build. A ZIP package for Intel Macs is outside this build matrix.

All compilation, automated testing, and packaging are configured in GitHub Actions. Package availability depends on a successful workflow run. The source archive contains source and artwork.

## Build locally

Install Rust 1.95, Node.js, the native prerequisites for Tauri on your OS, and FFmpeg 8.1.1. On Windows, use the x64 MSVC Rust toolchain and install Visual Studio Build Tools with **Desktop development with C++** and the WebView2 Runtime. The [dependency notes](docs/dependencies.md) and [reusable CI workflow](.github/workflows/platform.yml) list prerequisites and bundle targets.

Stage `ffmpeg` and `ffprobe` (with the `.exe` suffix on Windows) in `vendor/runtime/`, along with their notices. `scripts/build-ffmpeg.sh` builds the pinned tools under Bash, including MSYS2 MinGW on Windows. You can also stage the tools from the existing Windows portable package for a Windows development build. Keep the executable names unchanged.

In PowerShell, run the Windows validation and build from the source root.

```powershell
$env:AETHER_CODEC_DIR = (Resolve-Path vendor/runtime).Path
cargo generate-lockfile
cargo test --locked --release
node --test tests/queue.test.mjs tests/visualizer.test.mjs tests/lyrics-eq.test.mjs
npx --yes --package '@tauri-apps/cli@2.9.6' tauri build --target x86_64-pc-windows-msvc --bundles nsis -- --locked
```

Use `cargo generate-lockfile` on a fresh checkout that lacks a lockfile. The NSIS installer is under `target/x86_64-pc-windows-msvc/release/bundle/nsis/`. The Windows packaging script creates the portable ZIP and tests both layouts on CI. Linux and macOS can use the corresponding build targets in the reusable workflow.

## Play music

Select **Add music** to index one or more folders recursively. **Open files** and file drops add individual tracks. Search by title, artist, album, genre, or path. Click a track to play. Use its options button for queue and playlist actions, and click the current artwork to open Now Playing. In **Settings** you can change the theme, equalizer, output device, crossfade, playback speed, and other preferences.

Choose **Aurora** under **Settings → Appearance** for a dark forest canvas, mint playback controls, and the copper artwork on Home. Aurora uses its own mint accent. Your custom accent is available when switching back to the other themes.

Folder watchers trigger background reconciliation. At startup, Aether compares saved directory timestamps and reconciles changed roots. **Refresh** picks up offline edits that changed a file in place without updating the folder timestamp. Library tag, lyric and artwork edits are stored in Aether's database. Lyrics can also be read from an embedded text tag or a matching LRC or TXT file. Drag a track title onto a manual playlist in the sidebar to add it. Drag within the album column or use Shift + Up or Down on a focused track to reorder a manual playlist or the queue.

To look up metadata, choose **MusicBrainz** under **Settings → Metadata**, then open a track’s actions and choose **Look up metadata**. Selecting a result lets you save the matching tags and optionally fetch its front cover. Settings are stored in SQLite. [Example preferences](examples/preferences.json) show the stored values.

In **Now Playing → Lyrics**, Aether scrolls to the current line and sweeps a highlight across the text. Enhanced LRC uses the file’s word timestamps. Standard LRC estimates the sweep between line cues. Click a line to seek, or scroll ahead and select **Follow playback** to return. Plain lyrics remain readable and editable without timestamps.

When lyrics are missing, choose **Download lyrics** and confirm the LRCLIB search. Only the title and artist are sent. Preview a synced or plain version and select **Save to library**. Aether stores the selection in SQLite for offline playback and leaves the audio file unchanged.

The mini-player follows timed lyrics. In fullscreen (F11), the glow uses a color sampled from the cover and responds to playback energy. Missing or grayscale artwork uses the theme accent. Reduced motion keeps the glow steady.

Under **Settings > Audio output**, choose **Refresh devices** after connecting a DAC. Hi-Res indicates a driver-reported stream format of at least 24 bits at 88.2 kHz or above with the default channel count. Shared audio mixers and floating-point formats can differ from physical DAC resolution. The requested rate is optional and the active stream is shown during playback.

In **Settings → Equalizer**, choose **Import EQ file** for an AutoEq or Equalizer APO text preset, or **Browse AutoEq** to search headphone profiles and download one. Peak and shelf filters keep their supplied frequency, gain and Q. GraphicEQ curves are approximated using the ten graphic bands. Both flows apply and save the preset for offline reuse. [AutoEq project and headphone measurements](https://github.com/jaakkopasanen/AutoEq)

## Project documentation

- [Architecture and current scope](docs/architecture.md)
- [Dependencies, codec coverage, and FFmpeg attribution](docs/dependencies.md)
- [Versioning, releases, and optional signing](docs/releases.md)
- [Validation and performance](docs/performance.md)
- [License](LICENSE)

