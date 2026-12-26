# Aether 1.0.0 desktop security controls

Reviewed December 26, 2026 | Tauri 2 | `audio.aether.player`

This review covers selected configuration and source files in the desktop working tree at commit `46f821f`, including local edits present in `src/main.rs`. The working tree also had changes in `src/decoder.rs`. GPUI and Android are outside scope.

**Scope of evidence.** The review used source, isolated UI handlers with mocked commands, and a disposable SQLite database on Windows. No packaged app, provider traffic or bundled binaries were tested.

## How Aether handles online requests

The [README](../README.md) describes offline playback and optional online services. The desktop webview and Rust code make separate decisions about network access. The webview's content security policy alone cannot establish whether the app stays offline.

| Feature | Evidence in the working tree | Expected user experience |
| --- | --- | --- |
| MusicBrainz | In [main.rs](../src/main.rs), both `find_metadata` and `apply_metadata` call `metadata_enabled`. It requires the saved metadata preference to equal `musicbrainz`. | The track menu hides the lookup action until the user enables MusicBrainz. |
| Cover Art Archive | `apply_metadata` checks the same preference before requesting a cover and checks the returned image type before applying it. | A selected metadata match can supply artwork. |
| LRCLIB | [metadata.rs](../src/metadata.rs) sends the track title and, when present, the artist. The [architecture notes](architecture.md) describe a separate confirmation dialog. | The user can decline the search or preview results before saving lyrics. |
| AutoEq | The native `autoeq_file` command delegates downloads to [metadata.rs](../src/metadata.rs). | The README describes downloads as user-requested. |

In [metadata.rs](../src/metadata.rs), the shared HTTP client requires HTTPS and sets a 5-second connection timeout and a 15-second request timeout. The response reader checks HTTP status and rejects bodies over the caller's byte limit. The limits are 1,500,000 bytes for MusicBrainz search, 2,000,000 for LRCLIB search and 4,000,000 for cover art. These values apply to response bodies.

## Desktop window and local data

- [tauri.conf.json](../tauri.conf.json) loads the bundled `ui` directory and enables the global Tauri API. Its content security policy restricts scripts to the app origin, lists IPC endpoints for connections, permits same-origin and data images, and disables objects and base URLs.
- [default.json](../capabilities/default.json) assigns `core:default` to the `main` window. The app's own command registrations are listed separately in [main.rs](../src/main.rs).
- The [architecture notes](architecture.md) describe a local library database, latest play times, saved preferences and a rolling startup and scanner log. The [README](../README.md) says saved LRCLIB lyrics go into the database without modifying the source audio.
- The [desktop bundle configuration](../tauri.conf.json) maps `vendor/runtime/` into `codec/`. The [dependency notes](dependencies.md) identify FFmpeg and FFprobe as native tools for local media.

## Changes and verification

**Scanner privacy.** Previously the scanner wrote folder paths and raw errors to disk. [library.rs](../src/library.rs) now sends a separate fixed status for logging. The UI still receives the original message. The log writer in [main.rs](../src/main.rs) accepts only static strings. Existing entries in `aether.log` and `aether.previous.log` may retain personal paths. Review both files before sharing diagnostics.

**Codec provenance.** The [build script](../scripts/build-ffmpeg.sh) now records the FFmpeg and FFprobe source version, archive URL and verified archive SHA-256 in the bundled `FFmpeg-build.txt`. The script pins version 8.1.1 and disables codec networking. The digest covers the source archive, not the compiled binaries.

| Check | Local evidence | Remaining release check |
| --- | --- | --- |
| Offline use | The webview policy and codec build flags were reviewed. | With optional services off, monitor provider traffic during indexing, playback, search and playlist edits in a packaged build. |
| Consent | With mocked IPC, the MusicBrainz action followed the preference. Canceling LRCLIB sent no command. Accepting sent one search command. | Run the new native preference test and confirm cancellation produces no provider traffic. |
| Lyrics | On a temporary SQLite database, the app's SQL saved and replaced lyrics. After reopening, the updated text persisted and the WAV fixture was byte-identical. | Run the expanded [Rust integration test](../tests/core.rs) with the codec tools and repeat after a full app restart. |
| Logs | Reviewed each scanner callback and the log writer. | Scan a disposable folder, then make it unavailable. Verify that the UI shows the details while fresh logs contain only fixed statuses and timestamps. |
| Packaging | The [desktop policy test](../tests/desktop-policy.test.mjs) passed against the source configuration. The codec build script passed Bash syntax validation. | Compare the packaged permissions and content policy with source. Check the two tool versions against the bundled build record. |

All 16 Node tests passed. The local environment lacked Rust, the native codec tools and a packaged build. Record the build identifier and platform when completing the release checks.
