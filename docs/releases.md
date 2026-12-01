# CI and releases

Normal builds run on pulls requests, pushes to `main`, and manual workflow dispatch. Each matrix job installs its dependencies, checks Rust and JavaScript, runs generated-codec and library fixtures, compiles in release mode, and exercises the packaged layout. The Linux job also launches the packaged WebView under a virtual display and waits for the frontend to initialize. Tests use mock output samples and require no physical audio device.

The release matrix targets Windows x64 with NSIS and a portable ZIP, Ubuntu x64 with an AppImage, and Apple Silicon with an application ZIP. The build workflow resolves an initial Cargo lock when the source does not contain one, then uploads it as a separate artifact. Commit that file after the first successful CI run. Later jobs use it with Cargo's locked mode.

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

