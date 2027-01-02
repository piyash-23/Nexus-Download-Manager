import { useEffect, useState } from "react";
import { ipc, type MediaChoice } from "../lib/ipc";
import type { Category, Download } from "../types/download";

export function useDownloads() {
  const [items, setItems] = useState<Download[]>([]);
  const [notice, setNotice] = useState("");
  const [finished, setFinished] = useState<Download[]>([]);
  const report = (e: unknown) => setNotice(String(e));

  useEffect(() => {
    let alive = true;
    const sub = ipc.onUpdate((d) => {
      if (d.status === "completed") setFinished((f) => [...f, d]);
      setItems((l) => l.some((x) => x.id === d.id) ? l.map((x) => (x.id === d.id ? d : x)) : [d, ...l]);
    });
    sub.then(ipc.history).then((history) => {
      if (alive) setItems((live) => [
        ...live.filter((d) => !history.some((h) => h.id === d.id)),
        ...history.map((h) => live.find((d) => d.id === h.id) ?? h),
      ]);
    }).catch(report);
    return () => { alive = false; sub.then((off) => off()); };
  }, []);

  const add = async (url: string, category: Category, sha256?: string, dir?: string, media?: MediaChoice) => {
    const id = crypto.randomUUID();
    setNotice("");
    try {
      await (media ? ipc.startMedia(id, url, media, dir) : ipc.start(id, url, category, sha256, dir));
      return id;
    } catch (e) {
      report(e);
      return null;
    }
  };

  const toggle = (id: string) => {
    const d = items.find((x) => x.id === id);
    if (!d || d.status === "completed") return;
    const running = d.status === "downloading" || d.status === "queued";
    (running ? ipc.pause(id) : ipc.resume(id)).catch(report);
  };

  const remove = (id: string) => {
    ipc.remove(id).then(() => setItems((l) => l.filter((d) => d.id !== id))).catch(report);
  };

  const open = (path: string) => { ipc.openFile(path).catch(report); };
  const reveal = (path: string) => { ipc.openFolder(path).catch(report); };
  const openFolderFor = (id: string) => { ipc.openDownloadFolder(id).catch(report); };
  const dismissFinished = () => setFinished((f) => f.slice(1));

  return { openFolderFor, finished: finished[0], dismissFinished, open, reveal, items, toggle, remove, add, notice, clearNotice: () => setNotice("") };
}
