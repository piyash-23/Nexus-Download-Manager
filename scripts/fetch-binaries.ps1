$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$bin = Join-Path $PSScriptRoot "..\src-tauri\binaries"
$tmp = Join-Path $env:TEMP "nexus-bin"
New-Item -ItemType Directory -Force $bin, $tmp | Out-Null
$t = "x86_64-pc-windows-msvc"

Invoke-WebRequest "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe" -OutFile "$bin\yt-dlp-$t.exe"

Invoke-WebRequest "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip" -OutFile "$tmp\ffmpeg.zip"
Expand-Archive "$tmp\ffmpeg.zip" $tmp -Force
foreach ($name in "ffmpeg", "ffprobe") {
  $exe = Get-ChildItem $tmp -Recurse -Filter "$name.exe" | Select-Object -First 1
  Copy-Item $exe.FullName "$bin\$name-$t.exe" -Force
}

Invoke-WebRequest "https://github.com/denoland/deno/releases/latest/download/deno-$t.zip" -OutFile "$tmp\deno.zip"
Expand-Archive "$tmp\deno.zip" $tmp -Force
Copy-Item "$tmp\deno.exe" "$bin\deno-$t.exe" -Force
Remove-Item $tmp -Recurse -Force
Get-ChildItem $bin
