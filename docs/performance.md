# Validation and performance

## Windows workspace results

| Check | Result |
| --- | --- |
| JavaScript tests | Six pass across queue ordering, shuffle, repeat, session restore, FFT frequency placement and silent input |
| Bundled FFmpeg 8.1.1 | Seventeen generated container and codec cases produce stereo float PCM, including DSF and DFF. Corrupted FLAC is rejected. The album-art transcode produces a valid JPEG header. |
| SQLite 3.53.1 | The current schema and artwork foreign key were exercised against a 50,000-track synthetic catalog. A repeated FTS5 prefix search with a count and a 150-row page took 1.02 ms median and 1.36 ms p95 across 40 runs in memory. |
| Existing Windows 0.1.0 portable package | `--smoke-test` exits successfully after checking bundled FFmpeg, FFprobe and SQLite |
| Revised 0.2.0 native build | Pending a Rust and Cargo environment with the native build dependencies and registry access |
| Desktop playback and visual verification | The Windows WebView smoke launch timed out in the sandbox. Physical playback, the redesigned UI in WebView2, and live online lookup remain unverified. |

The SQLite result measures warm query execution and row retrieval for one moderately selective search. End-to-end search latency also includes the input debounce, database connection, serialization, IPC, artwork loading and rendering. All decoder results exercise the bundled codec tools through the same float PCM command shape as the player. Hardware and packaged UI checks require a native run.

## Design choices

- The CPAL callback reads the bounded PCM ring and applies volume. FFmpeg, DSP, persistence and artwork decoding run off the callback.
- FFmpeg bypasses the tempo filter at normal playback speed and converts to the negotiated device rate when necessary.
- Folder reconciliation uses timestamps, reuses indexed records for unchanged files and runs on its own SQLite connection. Search results are fetched by page.
- Artwork loads on demand, with at most three concurrent requests. Visualization collection activates only when the visualizer is in use, and its FFT runs in the UI.
- The tracker formats and MIDI require additional decoders. Shared-mode PCM output limits device access and bit-perfect playback. Consult the [compatibility notes](dependencies.md) and [architecture notes](architecture.md) for the current scope.

## Native acceptance checks

Test the package on a clean machine with the platform’s runtime and one wired and one Bluetooth output where available. Use short consecutive tracks from a gapless album, paired crossfade test tones and high-resolution files at 44.1, 96 and 192 kHz. Measure startup time, CPU and resident memory when idle and while scanning and playing. Exercise a disconnected library folder, file move, corrupted file, queue restore, playback-device change and the three appearance themes.
