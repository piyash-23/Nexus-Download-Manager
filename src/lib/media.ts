import { invoke } from "@tauri-apps/api/core";

export interface Choice { formatId: string; label: string; filesize: number | null }
export interface Entry { url: string; title: string; duration: number | null }
export interface Inspection {
  title: string; thumbnail: string | null; duration: number | null;
  formats: Choice[]; subtitles: string[]; entries: Entry[];
}
export interface MediaItem { id: string; url: string; title: string; size: number | null }

export interface MediaOptions { subtitles: string[]; embedThumbnail: boolean }

export const inspectMedia = (url: string) => invoke<Inspection | null>("inspect_media", { url });
export const queueMedia = (items: MediaItem[], formatId: string, options: MediaOptions, saveDir?: string) =>
  invoke<string[]>("queue_media", { items, formatId, options, saveDir });