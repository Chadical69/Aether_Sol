# Aether 1.0.0

Aether 1.0.0 brings your local music collection into an artwork-led desktop player with a native audio engine, synchronized lyrics, flexible playlists, and a fullscreen listening experience.

## Highlights

- **A library made for browsing** — Index folders or open individual audio files. Search your collection and browse tracks, albums, artists, genres, favorites, and recently played music.
- **Playback that stays organized** — Use a persistent queue, shuffle, repeat, crossfade, playback speed, and volume controls. Create manual and smart playlists, reorder tracks, and import or export M3U and M3U8 playlists.
- **Lyrics in step with the music** — Read embedded, sidecar, plain text, LRC, and enhanced LRC lyrics. Follow synchronized lines, seek from a lyric, and use smooth word highlighting. Search LRCLIB after confirmation, preview a match, and save lyrics to the local library for offline listening.
- **A more immersive way to listen** — Switch to the compact lyrics mini-player or fullscreen mode. Fullscreen pairs cover art with lyrics, samples an accent color from the artwork, and responds to playback with a gentle reactive glow. Controls fade while idle and return when you interact.
- **Shape your sound** — Fine tune the ten-band equalizer and playback effects. Import Equalizer APO presets or browse AutoEq headphone profiles.
- **Connect your audio gear** — Review output formats and sample rates reported by the system driver, refresh the device list, and choose an available sample rate. Aether identifies driver-reported Hi-Res capabilities.
- **Make Aether yours** — Choose Midnight, Aurora, AMOLED, or Light appearance, with custom accent colors where supported.
- **Stay connected to your desktop** — Use supported system media controls and keyboard shortcuts.

## Audio capability note

The Hi-Res indicator reflects the format capabilities reported by the operating system driver. It does not verify a DAC's physical signal path. This release uses shared-mode stereo PCM output. Bit-perfect output, exclusive device access, and native DSD playback are not supported.

## Privacy and network access

Local playback and library features work offline. MusicBrainz, Cover Art Archive, AutoEq, and LRCLIB features make network requests when you use them. Aether asks before searching LRCLIB and sends the selected track's title and artist. Lyrics are previewed before you save them. Saved lyrics stay in Aether's local database and do not modify the audio file.

## Supported platforms and downloads

The release build matrix targets Windows x64, Ubuntu x64, and Apple Silicon macOS. Available packages and checksums are published with the GitHub release after the release build and validation workflow succeeds. Windows builds are unsigned unless signing certificates are configured. macOS may require approval for an ad-hoc-signed app.

The Windows package includes FFmpeg tools licensed under LGPL 2.1 or later. The release provides licensing information and the corresponding FFmpeg source archive.
