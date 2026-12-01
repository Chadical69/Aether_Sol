#!/usr/bin/env bash
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
version=8.1.1
sha=b6863adde98898f42602017462871b5f6333e65aec803fdd7a6308639c52edf3
runtime="$repo/vendor/runtime"
scratch="$(mktemp -d)"
trap 'rm -rf -- "$scratch"' EXIT
archive="ffmpeg-$version.tar.xz"
mkdir -p "$runtime" "$repo/dist"
cd "$scratch"
curl --location --fail --silent --show-error --retry 4 -o "$archive" "https://ffmpeg.org/releases/$archive"
if command -v sha256sum >/dev/null; then
  actual="$(sha256sum "$archive" | cut -d ' ' -f 1)"
else
  actual="$(shasum -a 256 "$archive" | cut -d ' ' -f 1)"
fi
test "$sha" = "$actual"
tar -xf "$archive"
cd "ffmpeg-$version"
flags=(--disable-autodetect --disable-doc --disable-debug --disable-ffplay --disable-network --disable-avdevice --enable-static --disable-shared)
suffix=
jobs=4
case "$(uname -s)" in
  MSYS*|MINGW*|UCRT*) suffix=.exe; flags+=(--target-os=mingw32 --extra-ldflags=-static); jobs="$(nproc)" ;;
  Darwin) jobs="$(sysctl -n hw.logicalcpu)" ;;
  Linux) jobs="$(nproc)" ;;
esac
printf './configure %s\n' "${flags[*]}" | tee "$runtime/FFmpeg-build.txt"
./configure "${flags[@]}"
make -j "$jobs" "ffmpeg$suffix" "ffprobe$suffix"
for name in ffmpeg ffprobe; do
  install -m 755 "$name$suffix" "$runtime/$name$suffix"
  "$runtime/$name$suffix" -version
done
cp COPYING.LGPLv2.1 "$runtime/FFmpeg-COPYING.LGPLv2.1"
cp LICENSE.md "$runtime/FFmpeg-LICENSE.md"
cp "../$archive" "$repo/dist/Aether-FFmpeg-$version-Source.tar.xz"

