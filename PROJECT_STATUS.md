# Nexus Downloader: Status

## Stack
Tauri 2 · Rust/Tokio · React + TS · Tailwind 4 · SQLite

## Constraints
Free, local-only, no telemetry, no DRM bypass. Windows 10/11 + macOS.

## Roadmap
- [x] 1. Scaffold
- [x] 2. UI dashboard (mock data)
- [x] 3. SQLite persistence
- [x] 4. Segmented engine, retry, SHA-256
- [ ] 5. Queue (done: 3 active, duplicates); scheduler and speed limit pending
- [x] 6. IPC + live progress
- [ ] 7. Browser integration
- [ ] 8. Packaging

## Current step
Step 6 (quality selector, browser bridge, packaging): code delivered, awaiting verification

## Outstanding
- Step 5 (speed limit, tray, notifications, clipboard, custom categories, proxy): not merged into this code
- Scheduler page: not built
- Release builds: not yet tested on Windows or macOS

## Decisions
- Bridge: 127.0.0.1:48921, bearer token, pre-fills Add URL
- Sidecars only in tauri.bundle.conf.json, so dev needs no binaries

## Known issues
- Referrer, filename and cookies are not used for downloads
- Bundled yt-dlp updates only by rebuilding
