# Aether

Aether is an offline-first desktop player for local audio collections. Its interface brings library browsing, album artwork, playback, queue management, lyrics and audio settings into one window. The player is written in Rust with a Tauri desktop shell, SQLite indexing, CPAL output and bundled FFmpeg tools.

## Upload and get a build

1. Extract **Aether-source.zip** and put the contents of the `Aether` folder at the root of a GitHub repository. Include the hidden `.github` directory and dotfiles. Set the repository's default branch to `main`.
2. Open **Actions → Windows, Linux and macOS CI**. A push to `main` starts it automatically. You can also use **Run workflow**.
3. Open a successful run and scroll to **Artifacts**. Download the artifact for your operating system and extract GitHub's outer archive. If this is the repository's first build, retain the separately uploaded **Cargo-Lock** artifact and check its `Cargo.lock` into the repository for subsequent builds.
4. On Windows 11, either run the setup executable or extract the portable ZIP and run `Aether.exe` with the adjacent `codec` folder. On Linux, mark the AppImage executable and run it. On Apple Silicon, extract the macOS ZIP and move `Aether.app` to Applications. macOS may ask you to approve an ad-hoc-signed build. A ZIP package for Intel Macs is outside this build matrix.

All compilation, automated testing, and packaging are configured in GitHub Actions. Package availability depends on a successful workflow run. The source archive contains source and artwork.

## Play music

Select **Add music** to index one or more folders recursively. **Open files** and file drops add individual tracks. Search by title, artist, album, genre, or path. Click a track to play. Use its options button for queue and playlist actions, and click the current artwork to open Now Playing. In **Settings** you can change the theme, equalizer, output device, crossfade, playback speed, and other preferences.

Folder watchers trigger background reconciliation. At startup, Aether compares saved directory timestamps and reconciles changed roots. **Refresh** picks up offline edits that changed a file in place without updating the folder timestamp. Library metadata and lyric edits are stored in Aether's database. Lyrics can also be read from an embedded text tag or a matching LRC or TXT file.

## Project documentation

- [Architecture and current scope](docs/architecture.md)
- [Dependencies, codec coverage, and FFmpeg attribution](docs/dependencies.md)
- [Versioning, releases, and optional signing](docs/releases.md)
- [License](LICENSE)

