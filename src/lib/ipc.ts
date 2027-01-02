import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Category, Download } from "../types/download";

export interface MediaFormat { formatId: string; resolution: string; ext: string; filesize: number | null; separateAudio: boolean }
export interface MediaInfo { title: string; thumbnail: string | null; duration: number | null; formats: MediaFormat[] }
export interface MediaChoice { formatId: string; title: string; size: number | null }

export const ipc = {
  mediaInfo: (url: string) => invoke<MediaInfo | null>("fetch_media_info", { url }),
  startMedia: (id: string, url: string, m: MediaChoice, saveDir?: string) =>
    invoke<void>("start_media_download", { id, url, saveDir, ...m }),
  history: () => invoke<Download[]>("get_downloads_history"),
  start: (id: string, url: string, category: Category, sha256?: string, dir?: string) =>
    invoke<void>("start_download", { id, url, category, sha256, dir }),
  pause: (id: string) => invoke<void>("pause_download", { id }),
  resume: (id: string) => invoke<void>("resume_download", { id }),
  remove: (id: string) => invoke<void>("delete_download", { id }),
  openFile: (path: string) => invoke<void>("open_file", { path }),
  openFolder: (path: string) => invoke<void>("open_folder", { path }),
  openDownloadFolder: (id: string) => invoke<void>("open_download_folder", { id }),
  getDefaultFolder: () => invoke<string | null>("get_default_folder"),
  setDefaultFolder: (dir: string | null) => invoke<void>("set_default_folder", { dir }),
  bridgeToken: () => invoke<string>("get_bridge_token"),
  onBridgeAdd: (cb: (url: string) => void) => listen<{ url: string }>("bridge-add", (e) => cb(e.payload.url)),
  onUpdate: (cb: (d: Download) => void) => listen<Download>("download-update", (e) => cb(e.payload)),
};
