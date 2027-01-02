import { useEffect, useRef, useState } from "react";
import FolderField from "../../components/ui/FolderField";
import { categories } from "../../components/layout/Sidebar";
import { bytes } from "../../lib/format";
import { inspectMedia, queueMedia, type Inspection } from "../../lib/media";
import type { Category } from "../../types/download";

interface Props {
  initialUrl: string;
  onClose: () => void;
  onAdd: (
    url: string,
    c: Category,
    sha256?: string,
    dir?: string,
    meta?: { name?: string; size?: number }
  ) => void;
  onQueued?: (ids: string[]) => void;
}

const isWeb = (u: string) => {
  try {
    return ["http:", "https:"].includes(new URL(u).protocol);
  } catch {
    return false;
  }
};
const clock = (s: number) => new Date(s * 1000).toISOString().slice(11, 19);
const field = "w-full rounded border border-line bg-base px-3 py-1.5";

export default function AddUrlModal({
  initialUrl,
  onClose,
  onAdd,
  onQueued,
}: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const [url, setUrl] = useState(initialUrl);
  const [category, setCategory] = useState<Category>("Programs");
  const [sha, setSha] = useState("");
  const [dir, setDir] = useState("");

  const [format, setFormat] = useState("");
  const [name, setName] = useState<string | null>(null);
  const [tag, setTag] = useState(
    () => localStorage.getItem("nameResolution") === "1"
  );
  const [subs, setSubs] = useState<string[]>([]);
  const [thumb, setThumb] = useState(false);
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState("");
  const [probe, setProbe] = useState<{
    url: string;
    info: Inspection | null;
    error: string;
  }>({ url: "", info: null, error: "" });

  useEffect(() => {
    if (!ref.current?.open) ref.current?.showModal();
  }, []);

  const link = url.trim();

  useEffect(() => {
    if (!isWeb(link)) return;
    let stale = false;
    const done = (info: Inspection | null, error = "") => {
      if (stale) return;
      setProbe({ url: link, info, error });
      setName(null);
      setSubs([]);
      setPicked(new Set());
      setFailed("");
      setFormat(info?.formats[0]?.formatId ?? "");
    };
    const timer = setTimeout(
      () =>
        inspectMedia(link)
          .then((i) => done(i))
          .catch((e) => done(null, String(e))),
      600
    );
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [link]);

  const ready = probe.url === link;
  const info = ready ? probe.info : null;
  const playlist = !!info?.entries.length;
  const hls = format.startsWith("hls:");
  const checking = isWeb(link) && !ready;
  const error =
    failed ||
    (ready
      ? probe.error
      : link && !isWeb(link)
      ? "Enter an address starting with http:// or https://"
      : "");

  const toggle = <T,>(set: Set<T>, value: T) => {
    const next = new Set(set);
    if (!next.delete(value)) next.add(value);
    return next;
  };

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!ready || probe.error || busy) return;

    if (!info) {
      onAdd(link, category, sha.trim() || undefined, dir || undefined);
      onClose();
      return;
    }

    const chosen = info.formats.find((f) => f.formatId === format);
    const label =
      tag && chosen && format !== "mp3" && !playlist ? ` [${chosen.label}]` : "";
    const items = playlist
      ? info.entries
          .filter((_, i) => picked.has(i))
          .map((v) => ({
            id: crypto.randomUUID(),
            url: v.url,
            title: v.title,
            size: null,
          }))
      : [
          {
            id: crypto.randomUUID(),
            url: link,
            title: ((name ?? info.title).trim() || info.title) + label,
            size: chosen?.filesize ?? null,
          },
        ];

    setBusy(true);
    try {
      const queuedIds = await queueMedia(
        items,
        format,
        { subtitles: hls ? [] : subs, embedThumbnail: !hls && thumb },
        dir || undefined
      );
      onQueued?.(queuedIds);
      onClose();
    } catch (err) {
      setFailed(String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog
      ref={ref}
      onClose={onClose}
      className="m-auto max-h-[90vh] w-[32rem] overflow-y-auto rounded-lg border border-line bg-panel p-5 text-ink backdrop:bg-black/60"
    >
      <form onSubmit={submit} className="space-y-3">
        <h2 className="text-base font-semibold">
          {playlist ? "Download from playlist" : "Add URL"}
        </h2>
        <input
          autoFocus
          value={url}
          onChange={(e) => setUrl(e.target.value)}
          placeholder="https://"
          aria-label="Download URL"
          className={field}
        />
        {checking && (
          <p role="status" className="text-mute">
            Checking link
          </p>
        )}
        {info ? (
          <>
            <div className="flex gap-3">
              {info.thumbnail && (
                <img
                  src={info.thumbnail}
                  alt=""
                  referrerPolicy="no-referrer"
                  className="h-20 w-32 rounded object-cover"
                />
              )}
              <div className="min-w-0">
                <p className="line-clamp-2 font-semibold">{info.title}</p>
                {info.duration != null && (
                  <p className="text-mute">{clock(info.duration)}</p>
                )}
              </div>
            </div>
            {playlist ? (
              <>
                <label className="flex gap-2">
                  <input
                    type="checkbox"
                    checked={picked.size === Math.min(100, info.entries.length)}
                    onChange={(e) =>
                      setPicked(
                        new Set(
                          e.target.checked
                            ? info.entries.slice(0, 100).map((_, i) => i)
                            : []
                        )
                      )
                    }
                  />
                  Select all ({picked.size} of {info.entries.length}, 100 at most)
                </label>
                <ul className="max-h-48 overflow-y-auto rounded border border-line bg-base p-2">
                  {info.entries.map((v, i) => (
                    <li key={i}>
                      <label className="flex gap-2 py-0.5">
                        <input
                          type="checkbox"
                          checked={picked.has(i)}
                          onChange={() => setPicked(toggle(picked, i))}
                        />
                        <span className="min-w-0 flex-1 truncate" title={v.title}>
                          {v.title}
                        </span>
                        {v.duration != null && (
                          <span className="text-mute">{clock(v.duration)}</span>
                        )}
                      </label>
                    </li>
                  ))}
                </ul>
              </>
            ) : (
              <input
                value={name ?? info.title}
                onChange={(e) => setName(e.target.value)}
                aria-label="File name"
                className={field}
              />
            )}
            <select
              value={format}
              onChange={(e) => setFormat(e.target.value)}
              aria-label="Quality"
              className={field}
            >
              {info.formats.map((f) => (
                <option key={f.formatId} value={f.formatId}>
                  {f.label}
                  {f.filesize ? ` (about ${bytes(f.filesize)})` : ""}
                </option>
              ))}
            </select>
            {!hls && format !== "mp3" && info.subtitles.length > 0 && (
              <fieldset className="flex max-h-20 flex-wrap gap-3 overflow-y-auto">
                <legend className="text-mute">Subtitles</legend>
                {info.subtitles.map((code) => (
                  <label key={code} className="flex gap-1">
                    <input
                      type="checkbox"
                      checked={subs.includes(code)}
                      onChange={() => setSubs([...toggle(new Set(subs), code)])}
                    />
                    {code}
                  </label>
                ))}
              </fieldset>
            )}
            {!hls && (
              <label className="flex gap-2">
                <input
                  type="checkbox"
                  checked={thumb}
                  onChange={(e) => setThumb(e.target.checked)}
                />
                Embed thumbnail
              </label>
            )}
            {!playlist && (
              <label className="flex gap-2">
                <input
                  type="checkbox"
                  checked={tag}
                  onChange={(e) => {
                    setTag(e.target.checked);
                    localStorage.setItem(
                      "nameResolution",
                      e.target.checked ? "1" : "0"
                    );
                  }}
                />
                Add quality to the file name
              </label>
            )}
          </>
        ) : (
          <>
            <select
              value={category}
              onChange={(e) => setCategory(e.target.value as Category)}
              aria-label="Category"
              className={field}
            >
              {categories.map((c) => (
                <option key={c}>{c}</option>
              ))}
            </select>
            <input
              value={sha}
              onChange={(e) => setSha(e.target.value)}
              placeholder="SHA-256 (optional)"
              aria-label="SHA-256 checksum"
              className={field}
            />
          </>
        )}
        <FolderField value={dir} placeholder="Default folder" onChange={setDir} />
        {error && (
          <p role="alert" className="max-h-24 overflow-y-auto break-words text-bad">
            {error}
          </p>
        )}
        <div className="flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded border border-line px-4 py-1.5"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={
              !ready || !!probe.error || busy || (playlist && !picked.size)
            }
            className="rounded bg-accent px-4 py-1.5 font-semibold text-base"
          >
            {playlist ? `Download ${picked.size}` : "Start Download"}
          </button>
        </div>
      </form>
    </dialog>
  );
}