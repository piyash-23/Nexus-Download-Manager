import type { Download } from "../types/download";

export function bytes(n: number) {
  if (!n) return "0 B";
  const u = ["B", "KB", "MB", "GB", "TB"];
  const i = Math.min(Math.floor(Math.log(n) / Math.log(1024)), u.length - 1);
  return `${(n / 1024 ** i).toFixed(i ? 1 : 0)} ${u[i]}`;
}
export const speed = (n: number) => (n ? `${bytes(n)}/s` : "—");
export const percent = (d: Download) => (d.size ? (d.downloaded / d.size) * 100 : 0);
export function eta(d: Download) {
  if (d.status !== "downloading" || !d.speed || !d.size) return "—";
  const s = Math.ceil((d.size - d.downloaded) / d.speed);
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60);
  return h ? `${h}h ${m}m` : m ? `${m}m ${s % 60}s` : `${s}s`;
}
