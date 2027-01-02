import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";

interface Update { current: string; latest: string; source: string }

export default function YtdlpUpdate() {
  const [info, setInfo] = useState<Update | null>(null);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const button = "rounded border border-line px-3 py-1 hover:bg-line";

  const run = async (task: () => Promise<void>) => {
    setBusy(true);
    setMessage("Working");
    try { await task(); } catch (e) { setMessage(String(e)); } finally { setBusy(false); }
  };
  const check = () => run(async () => {
    const next = await invoke<Update>("check_ytdlp_update");
    setInfo(next);
    setMessage(next.current === next.latest ? `yt-dlp ${next.current} is up to date` : `Version ${next.latest} is available (you have ${next.current})`);
  });
  const update = () => run(async () => {
    setMessage(await invoke<string>("update_ytdlp"));
    setInfo(null);
  });

  return (
    <div className="flex flex-wrap items-center gap-2">
      <button className={button} disabled={busy} onClick={check}>Check for yt-dlp update</button>
      {info && info.current !== info.latest && info.source === "managed" && (
        <button className={button} disabled={busy} onClick={update}>Update now</button>
      )}
      <span role="status" className="text-mute">{message}</span>
    </div>
  );
}