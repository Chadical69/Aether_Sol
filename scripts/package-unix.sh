#!/usr/bin/env bash
set -euo pipefail
target="$1"
version="$2"
bundle="target/$target/release/bundle"
mkdir -p dist
case "$target" in
  x86_64-unknown-linux-gnu)
    files=("$bundle"/appimage/*.AppImage)
    [[ ${#files[@]} -eq 1 && -s "${files[0]}" ]]
    app="$PWD/dist/Aether-$version-Linux-x64.AppImage"
    cp "${files[0]}" "$app"
    chmod +x "$app"
    temp="$(mktemp -d)"
    trap 'rm -rf -- "$temp"' EXIT
    (
      cd "$temp"
      "$app" --appimage-extract >/dev/null
      codec="$(find squashfs-root -type f -name ffmpeg | head -n 1)"
      [[ -n "$codec" && -x "$codec" && -x "$(dirname "$codec")/ffprobe" ]]
      env -u AETHER_CODEC_DIR APPDIR="$PWD/squashfs-root" squashfs-root/AppRun --smoke-test
      env -u AETHER_CODEC_DIR APPDIR="$PWD/squashfs-root" AETHER_UI_SMOKE_DIR="$PWD/smoke-data" \
        timeout --kill-after=5 60 xvfb-run -a dbus-run-session -- squashfs-root/AppRun
    )
    ;;
  aarch64-apple-darwin)
    app="$bundle/macos/Aether.app"
    test -x "$app/Contents/MacOS/aether"
    test -x "$app/Contents/Resources/codec/ffmpeg"
    env -u AETHER_CODEC_DIR "$app/Contents/MacOS/aether" --smoke-test
    codesign --verify --deep --strict "$app"
    ditto -c -k --sequesterRsrc --keepParent "$app" "dist/Aether-$version-macOS-arm64.zip"
    ;;
  *) printf 'Unknown target: %s\n' "$target" >&2; exit 2 ;;
esac

