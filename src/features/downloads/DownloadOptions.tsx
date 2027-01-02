import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

interface Options { priority: number; limitKbps: number }

export default function DownloadOptions({ id }: { id: string }) {
  const [options, setOptions] = useState<Options>({ priority: 0, limitKbps: 0 });
  const [message, setMessage] = useState("");
  useEffect(() => {
    setMessage("");
    invoke<Options>("get_download_options", { id }).then(setOptions).catch((e) => setMessage(String(e)));
  }, [id]);

  const save = (next: Options) => {
    setOptions(next);
    invoke("set_download_options", { id, ...next }).then(() => setMessage("Saved")).catch((e) => setMessage(String(e)));
  };
  const field = "rounded border border-line bg-base px-2 py-1";

  return (
    <div className="mt-2 flex flex-wrap items-center gap-3">
      <label>Priority{" "}
        <select className={field} value={options.priority} onChange={(e) => save({ ...options, priority: Number(e.target.value) })}>
          <option value={1}>High</option><option value={0}>Normal</option><option value={-1}>Low</option>
        </select>
      </label>
      <label>Limit KB/s{" "}
        <input type="number" min={0} className={`${field} w-24`} value={options.limitKbps}
          onChange={(e) => setOptions({ ...options, limitKbps: Math.max(0, Math.floor(Number(e.target.value) || 0)) })}
          onBlur={() => save(options)} />
      </label>
      <span role="status" className="text-mute">{message}</span>
    </div>
  );
}
