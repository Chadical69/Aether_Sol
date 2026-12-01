# Architecture and current scope

The Tauri boundary in `src/main.rs` exposes typed commands. The local HTML, CSS and JavaScript in `ui/` render the application and manage navigation, preferences, and the persistent queue. They use no frontend package dependencies. `src/media.rs` integrates with Windows system transport, macOS Now Playing, and Linux MPRIS where the desktop session supports them.

The `audio` module owns a CPAL output stream on a controller thread. A decoding thread reads stereo floating-point PCM from the FFmpeg process and applies the equalizer, ReplayGain, fade envelopes, balance and stereo width. The stream's callback consumes a bounded, preallocated single-producer/single-consumer buffer, applies volume, updates playback position, and writes visualization samples to an atomic ring. It never makes file, SQLite or UI calls. The visualizer operates in the frontend and runs only on the active Now Playing screen. Playback uses a common output stream across staged track transitions. Crossfade uses an equal-power blend when a successor and reliable duration are available. Actual gapless behavior depends on container timing, encoder padding, and how quickly the successor starts.

The `decoder` module probes local tracks through FFprobe and reads embedded artwork with FFmpeg. Sidecar images and lyrics are resolved offline. The `library` module reconciles changed folders on a worker connection. The UI uses paginated FTS5 queries for catalog browsing and a separate connection for writes. A single unambiguous rename can preserve its library ID. **Possible Duplicates** uses title, artist and file size as a candidate match.

The `playlist` module implements ordered manual playlists, query-backed smart playlists, and local M3U/M3U8 import and export. Session state is restored paused. Metadata overrides survive a rescan. Playback history stores each track's latest play time.

## Scope limits for this revision

- Output uses shared WASAPI on Windows, ALSA on Linux, and Core Audio on macOS. Linux can use the system's ALSA compatibility routes where configured. Direct PipeWire and PulseAudio clients, DirectSound, ASIO, and exclusive-device negotiation are pending. Audio is rendered as stereo PCM with resampling to the selected device format. Native DSD and bit-perfect output are pending.
- MIDI synthesis, tracker modules, online metadata providers, and tag write-back into media files are pending. The scanner and player can identify native FFmpeg formats, with coverage described in the dependency notes.
- A track-change alert is displayed inside Aether. Windows media keys are integrated through system transport controls. Dedicated Windows taskbar thumbnail buttons are pending.
- Native-device playback quality, physical latency, battery usage, and packaging on clean end-user machines require validation beyond hosted-runner smoke checks.

