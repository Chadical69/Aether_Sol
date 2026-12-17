# Aether for Android

This branch targets Android 11 and newer on ARM64. It uses the desktop Rust library, playback engine, SQLite schema, DSP, playlist logic and web interface. The Android build has not yet been verified on a device.

## Using the phone layout

Open the menu beside Search to browse the library or change settings. Tap the playing track to open Now Playing. In portrait fullscreen, lyrics appear below the cover. In landscape, they appear beside it. Select the mini-player and go Home for picture-in-picture on supported devices. Android Back closes dialogs, navigation, fullscreen or compact mode before returning to the previous page.

**Add music** copies files from a selected folder into private storage. Allow enough free space for a second copy. Folder import includes matching lyrics and cover files. Use **Settings → Library folders → Refresh** to import changes. Removing an original does not delete its imported copy. Removing a folder from the library removes the index entries. App data and imported copies are removed when you clear app storage. Keep the originals.

Import music before importing an M3U or M3U8 playlist. Aether matches paths against the library and skips ambiguous filenames. Exported playlists contain paths to private copies, so other apps may need path changes.

## Build a candidate

The [Android workflow](../.github/workflows/android.yml) builds a debug APK on pushes to `release/android`. Open **Actions → Build Android APK and AAB**, select the run, then download the **Aether-Android-arm64** artifact. Extract it to find the APK and `SHA256SUMS.txt`. Signed builds also include an AAB. The **Android-build-sources** artifact contains the FFmpeg source archive and Cargo lockfile. The workflow does not publish to a store.

For a local Linux x64 build, use JDK 17, Node 22, Rust 1.95, Android SDK 36, CMake 3.22.1 and Tauri CLI 2.9.6. CI uses the Ubuntu runner's latest preinstalled NDK (`ANDROID_NDK_LATEST_HOME`). Export `ANDROID_HOME` and `NDK_HOME` pointing to your SDK and NDK directories, then from a clean checkout run the following.

```bash
cargo install tauri-cli --version '=2.9.6' --locked
cargo tauri android init --ci
cargo tauri icon assets/icon.png
bash scripts/build-ffmpeg.sh android
node android/prepare.mjs
cargo tauri android build --target aarch64 --apk true --debug --ci
```

Gradle records the CLI launcher during initialization. If an earlier build failed with `Cannot find module .../tauri`, move the old `gen/android` directory aside and regenerate it with `cargo tauri android init --ci`.

The preparation step overlays these Kotlin files on the generated project and packages the ARM64 FFmpeg tools for extraction into the native library directory. Use separate checkouts for Android and desktop builds because the codec build writes to `vendor/runtime`.

For a signed candidate, configure the Actions secrets `AETHER_KEYSTORE_BASE64` (base64 upload keystore), `AETHER_STORE_PASSWORD`, `AETHER_KEY_ALIAS` and `AETHER_KEY_PASSWORD`. Once the workflow is on the default branch, choose **Run workflow**, select a trusted Android revision and enable **Sign with the Android upload key**. Retain the upload key for updates. Keep the FFmpeg source archive and notices with the distribution.

## Parity checks before release

- Install the APK and a bundle-generated split build. Check native codec startup on 4 KB and 16 KB page devices. Import and play MP3, FLAC, AAC and DSD fixtures offline.
- Exercise search, albums, favorites, folder refresh, playlist order, queue restore, next-track transitions, shuffle, repeat and crossfade. Check sidecar, embedded and downloaded lyrics after relaunch.
- Check all themes, synced highlighting, glow, reduced motion, visualizers, equalizer, AutoEq import, metadata and artwork changes. Check file selection and cancellation with different storage providers.
- Check volume and audio focus during calls, unplugging headphones, Bluetooth controls, notification transport, screen-off playback across several tracks, sleep timer, rotation, Back and picture-in-picture.
- Compare reported device formats with wired, Bluetooth and USB DAC routes. Android decides which routes and stream formats the app can use. Verify actual routing and resampling on hardware.

Android uses a media session and picture-in-picture in place of desktop global shortcuts and always-on-top windows. Automatic source folder watching and desktop file drops have no direct Android equivalent in this build. Full background queue progression, external DAC selection, signing and installation remain unverified.
