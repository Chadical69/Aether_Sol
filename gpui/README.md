# Aether for Windows · GPUI preview

The Windows x64 entry point is `gpui/Cargo.toml`. This target uses GPUI and the existing Rust library in `src/lib.rs`. It embeds the original logo and hero image and draws the icon paths with GPUI. The repository root still builds the Tauri reference app.

## Get a Windows build

Pushing `desktop/gpui-windows` runs **Aether GPUI Windows x64**. Download **Aether-GPUI-Windows-x64** from the successful run, extract the whole ZIP and start `Aether.exe`. Keep the `codec` folder next to the executable. This preview is unsigned.

The workflow resolves dependencies, checks the Windows dependency tree for WebView packages, builds the project's checksum-pinned FFmpeg and FFprobe, runs the Rust tests and starts the packaged executable with `--smoke-test`. The smoke test checks SQLite, codecs and embedded images without opening a GPU window. The second artifact includes the dependency lockfile and matching FFmpeg source. Keep the first successful lockfile at `gpui/Cargo.lock` for reproducible dependency resolution.

## Library and controls

On first launch the app copies the existing Aether SQLite library, if present, into `%APPDATA%\audio.aether.player.gpui\library.db` using SQLite backup. The two apps then save changes independently. Music paths still refer to the original audio files.

- Use Ctrl+K to search, Space to pause or resume and F11 or Escape to enter or leave fullscreen.
- Click the artwork to open Now Playing. Click a timed line to seek. Scroll to stop following and choose **Follow playback** to resume.
- Use the mini-player button in the toolbar and **Pin** to keep it above other windows.
- Use a track's three-dot menu for tags, covers, Play next and playlists. Drag a queue or playlist handle, or select the handle and use Shift+Up or Shift+Down.
- Use **Settings** for watched folders, output device and rate, effects, EQ, AutoEq, appearance and sleep timer. Online lookups require a user action.

## Windows verification

Compare both apps with the same library, output device, rate, EQ, display scaling and track. Check the home grid, search, synced words, fullscreen edge glow, controls after three seconds of inactivity, mini-player, queue transitions, media keys and session restore. Test both a track with embedded artwork and one with no artwork.

Measure private working set and change in CPU time over one minute per mode after startup and scanning settle. Include child processes for codecs and WebView where applicable. Compare paused, library playback, Now Playing, fullscreen and mini-player separately. No measurements or visual sign-off have been recorded.

This preview uses simpler text editors and tag dialogs, discrete seek and EQ clicks, and a limited set of thumbnails per page. Lyrics and glow transitions differ from the CSS version. Check input methods, keyboard accessibility, visual fidelity and GPU compatibility on Windows before considering a release.
