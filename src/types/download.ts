export type Status = "downloading" | "paused" | "completed" | "queued" | "failed";
export type Category = "Programs" | "Video" | "Music" | "Documents" | "Compressed";
export type View = "all" | "downloading" | "completed" | "queued" | "failed" | "categories" | "scheduler" | "settings";

export interface Download {
  id: string;
  name: string;
  category: Category;
  size: number;
  downloaded: number;
  speed: number;
  status: Status;
  connections: number;
  url: string;
  path: string;
  error?: string;
  contentType?: string;
}
