#!/usr/bin/env bash
# Usage: FFMPEG=/path/ffmpeg FFPROBE=/path/ffprobe bash scripts/fetch-binaries.sh
# Use static builds: Homebrew's ffmpeg will not run on other Macs.
set -euo pipefail
: "${FFMPEG:?set FFMPEG to a static ffmpeg}" "${FFPROBE:?set FFPROBE to a static ffprobe}"
bin="$(cd "$(dirname "$0")/.." && pwd)/src-tauri/binaries"
mkdir -p "$bin"
t="$(rustc -vV | sed -n 's/^host: //p')"
curl -fL -o "$bin/yt-dlp-$t" https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos
curl -fL -o /tmp/deno.zip "https://github.com/denoland/deno/releases/latest/download/deno-$t.zip"
unzip -o /tmp/deno.zip -d /tmp/deno-bin
cp /tmp/deno-bin/deno "$bin/deno-$t"
cp "$FFMPEG" "$bin/ffmpeg-$t"
cp "$FFPROBE" "$bin/ffprobe-$t"
chmod +x "$bin"/*
