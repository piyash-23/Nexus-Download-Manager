import { useEffect, useRef, useState } from "react";
import FolderField from "../../components/ui/FolderField";
import { categories } from "../../components/layout/Sidebar";
import { bytes } from "../../lib/format";
import { ipc, type MediaChoice, type MediaInfo } from "../../lib/ipc";
import type { Category } from "../../types/download";

interface Props {
  initialUrl: string;
  onClose: () => void;
  onAdd: (url: string, c: Category, sha256?: string, dir?: string, media?: MediaChoice) => void;
}
const isWeb = (u: string) => {
  try { return ["http:", "https:"].includes(new URL(u).protocol); } catch { return false; }
};
const clock = (s: number) => new Date(s * 1000).toISOString().slice(11, 19);

export default function AddUrlModal({ initialUrl, onClose, onAdd }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const [url, setUrl] = useState(initialUrl);
  const [category, setCategory] = useState<Category>("Programs");
  const [sha, setSha] = useState("");
  const [dir, setDir] = useState("");
  const [format, setFormat] = useState("");
  const [name, setName] = useState<string | null>(null);
  const [tag, setTag] = useState(() => localStorage.getItem("nameResolution") === "1");
  const [probe, setProbe] = useState<{ url: string; info: MediaInfo | null; error: string }>({ url: "", info: null, error: "" });
  useEffect(() => { if (!ref.current?.open) ref.current?.showModal(); }, []);

  const link = url.trim();
  useEffect(() => {
    if (!isWeb(link)) return;
    let stale = false;
    const done = (info: MediaInfo | null, error = "") => {
      if (stale) return;
      setProbe({ url: link, info, error });
      setName(null);
      setFormat(info?.formats[0]?.formatId ?? "");
    };
    const timer = setTimeout(() => ipc.mediaInfo(link).then((i) => done(i)).catch((e) => done(null, String(e))), 600);
    return () => { stale = true; clearTimeout(timer); };
  }, [link]);

  const ready = probe.url === link;
  const info = ready ? probe.info : null;
  const checking = isWeb(link) && !ready;
  const error = ready ? probe.error : link && !isWeb(link) ? "Enter an address starting with http:// or https://" : "";

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!ready || probe.error) return;
    const chosen = info?.formats.find((f) => f.formatId === format);
    const label = tag && chosen && chosen.formatId !== "mp3" ? ` [${chosen.resolution}]` : "";
    const title = ((name ?? info?.title ?? "").trim() || info?.title || "video") + label;
    onAdd(link, category, info ? undefined : sha.trim() || undefined, dir || undefined,
      info && chosen ? { formatId: chosen.formatId, title, size: chosen.filesize } : undefined);
    onClose();
  };
  const field = "w-full rounded border border-line bg-base px-3 py-1.5";

  return (
    <dialog ref={ref} onClose={onClose}
      className="m-auto w-[30rem] rounded-lg border border-line bg-panel p-5 text-ink backdrop:bg-black/60">
      <form onSubmit={submit} className="space-y-3">
        <h2 className="text-base font-semibold">Add URL</h2>
        <input autoFocus value={url} onChange={(e) => setUrl(e.target.value)}
          placeholder="https://" aria-label="Download URL" className={field} />
        {checking && <p role="status" className="text-mute">Checking link</p>}
        {info ? (
          <>
            <div className="flex gap-3">
              {info.thumbnail && <img src={info.thumbnail} alt="" referrerPolicy="no-referrer" className="h-20 w-32 rounded object-cover" />}
              <div className="min-w-0">
                <p className="line-clamp-2 font-semibold">{info.title}</p>
                {info.duration != null && <p className="text-mute">{clock(info.duration)}</p>}
              </div>
            </div>
            <input value={name ?? info.title} onChange={(e) => setName(e.target.value)} aria-label="File name" className={field} />
            <select value={format} onChange={(e) => setFormat(e.target.value)} aria-label="Quality / Resolution" className={field}>
              {info.formats.map((f) => (
                <option key={f.formatId} value={f.formatId}>
                  {f.resolution} {f.ext.toUpperCase()}{f.separateAudio ? ", video + audio merged" : ""}{f.filesize ? ` (about ${bytes(f.filesize)})` : ""}
                </option>
              ))}
            </select>
            {info.formats.filter((f) => f.formatId !== "mp3").length === 1 && (
              <p className="text-mute">Only one video quality is available from this link.</p>
            )}
            <label className="flex gap-2">
              <input type="checkbox" checked={tag} onChange={(e) => {
                setTag(e.target.checked);
                localStorage.setItem("nameResolution", e.target.checked ? "1" : "0");
              }} />
              Add resolution to the file name
            </label>
            {Math.max(0, ...info.formats.map((f) => parseInt(f.resolution) || 0)) <= 480 && (
              <p className="text-warn">Nothing above 480p was offered. Update yt-dlp and check that Deno is installed.</p>
            )}
          </>
        ) : (
          <>
            <select value={category} onChange={(e) => setCategory(e.target.value as Category)} aria-label="Category" className={field}>
              {categories.map((c) => <option key={c}>{c}</option>)}
            </select>
            <input value={sha} onChange={(e) => setSha(e.target.value)}
              placeholder="SHA-256 (optional)" aria-label="SHA-256 checksum" className={field} />
          </>
        )}
        <FolderField value={dir} placeholder="Default folder" onChange={setDir} />
        {error && <p role="alert" className="max-h-24 overflow-y-auto break-words text-bad">{error}</p>}
        <div className="flex justify-end gap-2">
          <button type="button" onClick={onClose} className="rounded border border-line px-4 py-1.5">Cancel</button>
          <button type="submit" disabled={!ready || !!probe.error}
            className="rounded bg-accent px-4 py-1.5 font-semibold text-base">Start Download</button>
        </div>
      </form>
    </dialog>
  );
}
