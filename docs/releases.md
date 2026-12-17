# CI and releases

Normal builds run on pull requests, pushes to `main`, and manual workflow dispatch. Each matrix job installs its dependencies, checks Rust and JavaScript, runs generated-codec and library fixtures, compiles in release mode, and exercises the packaged layout. The Linux job also launches the packaged WebView under a virtual display and waits for the frontend to initialize. Tests use mock output samples and require no physical audio device.

The release matrix targets Windows x64 with NSIS and a portable ZIP, Ubuntu x64 with an AppImage, and Apple Silicon with an application ZIP. The build workflow resolves an initial Cargo lock when the source does not contain one, then uploads it as a separate artifact. Commit that file after the first successful CI run. Later jobs use it with Cargo's locked mode. There is no checked-in `Cargo.lock` yet, so a successful CI run must supply and verify it before release packaging can build in locked mode.

## 0.2.0 release notes

Release notes for the current source version. The release workflow has not yet published a tagged build.

### Highlights

- A refreshed Aether interface with album artwork, clearer catalogue and Now Playing layouts, responsive controls, animated toggles, and smoother transitions.
- Synchronized LRC and enhanced LRC lyrics with word highlighting and eased scrolling. Search LRCLIB after confirmation, preview matches, and save lyrics to the local library.
- A compact lyrics mini-player and a fullscreen listening view with album artwork, a color sampled from its cover, a music-reactive glow, and controls that hide while idle.
- Driver-reported audio device formats and sample rates, with a Hi-Res capability label and a refresh action for newly connected DACs.
- Four appearance themes, configurable accent colors where supported, playlists, a persistent queue, playback effects, and AutoEq profiles.

### Audio capability note

Hi-Res describes the format capabilities reported by the operating system driver. It does not verify the physical DAC signal path. Aether currently uses shared-mode stereo PCM output and does not provide bit-perfect, exclusive-device, or native DSD playback.

### Downloads

No release packages are available yet. Pushing a `v0.2.0` tag runs the release build and validation workflow. The workflow verifies Windows x64 installer and portable ZIP packages, an Ubuntu x64 AppImage, an Apple Silicon macOS ZIP, FFmpeg source, and SHA-256 checksums before publication. Windows packages are unsigned unless certificate secrets are configured. macOS may use ad-hoc signing when Developer ID credentials are unavailable.

## Publish

1. Bump the version in `Cargo.toml` and `tauri.conf.json`. Update the checked-in dependency lock through the CI dependency refresh flow when the manifest changes.
2. Push the commit to `main` and inspect the completed checks.
3. Create and push the matching tag, for example `v0.1.0`. GitHub runs the same matrix and rechecks its packages.
4. When all jobs and inventory checks pass, the workflow creates a draft, attaches all four packages, the exact FFmpeg archive, and `SHA256SUMS.txt`, then publishes the release. If uploading fails, check for a draft before rerunning the publish job.

For an update that invalidates the checked-in lock, remove that file in the update branch, run CI, and commit the replacement from the successful run. This includes the first update to the Tauri dependency pins if the repository already has a lockfile from an earlier revision. The reusable workflow prints the selected Tauri desktop runtime dependencies before compiling. Update the coordinated Tauri pins in `Cargo.toml` together when upgrading the desktop runtime. The selected Rust and Tauri CLI versions are pinned in the reusable workflow. The hosted OS package repositories and Tauri's bundle tooling can change independently of those pins.

## Optional signing

Add secrets only to the repository running tagged releases.

| Platform | GitHub Actions secrets |
| --- | --- |
| Windows Authenticode | `WINDOWS_PFX` as base64 and `WINDOWS_PFX_PASSWORD` |
| macOS Developer ID signing | `APPLE_CERTIFICATE` as base64, `APPLE_CERTIFICATE_PASSWORD`, and `APPLE_SIGNING_IDENTITY` |
| macOS notarization | The signing secrets above, plus `APPLE_ID`, `APPLE_PASSWORD` as an app-specific password, and `APPLE_TEAM_ID` |

Windows builds without the certificate are unsigned. macOS defaults to ad-hoc signing when Developer ID secrets are absent. Protect release tags and check the signer and notarization status before wider distribution. See the official [Tauri macOS signing documentation](https://v2.tauri.app/distribute/sign/macos/).

