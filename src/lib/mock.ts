import type { Category, Download, Status } from "../types/download";

const MB = 1024 ** 2;
const make = (id: string, name: string, category: Category, sizeMb: number, ratio: number, status: Status): Download => ({
  id, name, category, status,
  size: sizeMb * MB,
  downloaded: sizeMb * MB * ratio,
  speed: status === "downloading" ? 6 * MB : 0,
  connections: status === "downloading" ? 8 : 0,
  url: `https://example.com/files/${name}`,
  path: `C:\\Users\\You\\Downloads\\${category}\\${name}`,
});

export const mockDownloads: Download[] = [
  make("1", "ubuntu-desktop-amd64.iso", "Programs", 5800, 0.42, "downloading"),
  make("2", "conference-talk-1080p.mp4", "Video", 1450, 0.77, "downloading"),
  make("3", "project-assets.zip", "Compressed", 820, 0.3, "paused"),
  make("4", "user-manual.pdf", "Documents", 18, 1, "completed"),
  make("5", "field-recording.flac", "Music", 96, 0, "queued"),
  make("6", "dataset-archive.tar.gz", "Compressed", 2300, 0.11, "failed"),
];
