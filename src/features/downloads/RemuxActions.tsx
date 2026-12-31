import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

export default function RemuxActions({ id }: { id: string }) {
  const [partial, setPartial] = useState<string | null>(null);
  const [message, setMessage] = useState("");
  useEffect(() => {
    setMessage("");
    invoke<string | null>("partial_info", { id }).then(setPartial).catch(() => setPartial(null));
  }, [id]);
  if (!partial) return null;
  const run = (command: string) => invoke(command, { id }).catch((e) => setMessage(String(e)));
  const button = "rounded border border-line px-3 py-1 hover:bg-line";
  return (
    <div className="mt-2 flex flex-wrap items-center gap-2">
      <button className={button} onClick={() => run("retry_remux")}>Retry Remux</button>
      <button className={button} onClick={() => run("open_partial")}>Open Folder</button>
      <span role="status" className="text-bad">{message}</span>
    </div>
  );
}
