import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Download } from "../../types/download";

export default function FailurePanel({ item }: { item: Download }) {
  const [partial, setPartial] = useState(false);
  const [log, setLog] = useState("");
  const [message, setMessage] = useState("");
  const { id, error } = item;

  useEffect(() => {
    setMessage("");
    invoke<string | null>("partial_info", { id }).then((p) => setPartial(!!p)).catch(() => setPartial(false));
    invoke<string | null>("get_failure_log", { id }).then((l) => setLog(l ?? "")).catch(() => setLog(""));
  }, [id, error]);

  const run = (command: string) => {
    setMessage("");
    invoke(command, { id }).catch((e) => setMessage(String(e)));
  };
  const copy = () => navigator.clipboard.writeText([error, log].filter(Boolean).join("\n\n"))
    .then(() => setMessage("Copied")).catch(() => setMessage("Could not copy"));
  const button = "rounded border border-line px-3 py-1 hover:bg-line";

  return (
    <div className="mt-2 space-y-2">
      <p role="alert" className="select-text break-words text-bad">{error ?? "Download failed"}</p>
      <div className="flex flex-wrap items-center gap-2">
        <button className={button} onClick={() => run("open_download_folder")}>Open Folder</button>
        {partial && <button className={button} onClick={() => run("open_partial")}>Open Partial</button>}
        {partial && <button className={button} onClick={() => run("retry_remux")}>Retry Remux</button>}
        <button className={button} onClick={copy}>Copy Error</button>
        <span role="status" className="text-mute">{message}</span>
      </div>
      {log && (
        <details>
          <summary className="cursor-pointer text-mute">Downloader log</summary>
          <pre className="max-h-40 select-text overflow-auto whitespace-pre-wrap rounded border border-line bg-base p-2 text-xs">{log}</pre>
        </details>
      )}
    </div>
  );
}
