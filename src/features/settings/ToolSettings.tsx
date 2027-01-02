import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

interface Status { name: string; path: string | null; source: string | null; version: string | null; custom: string }

export default function ToolSettings() {
  const [tools, setTools] = useState<Status[]>([]);
  const [message, setMessage] = useState("Checking tools");
  const check = useCallback(() => {
    setMessage("Checking tools");
    return invoke<Status[]>("get_tool_status")
      .then((list) => { setTools(list); setMessage(""); })
      .catch((e) => setMessage(String(e)));
  }, []);
  useEffect(() => { check(); }, [check]);

  const save = (name: string, path: string) => {
    const paths = Object.fromEntries(tools.map((t) => [t.name, t.name === name ? path : t.custom]));
    invoke("set_tool_paths", { paths }).then(check).catch((e) => setMessage(String(e)));
  };
  const button = "rounded border border-line px-3 py-1 hover:bg-line";

  return (
    <fieldset className="space-y-3">
      <legend className="mb-2 font-semibold">Download tools</legend>
      {tools.map((t) => (
        <div key={t.name} className="space-y-1">
          <div className="flex items-center gap-2">
            <span className="w-16 font-semibold">{t.name}</span>
            <span className={`flex-1 ${t.version ? "text-ok" : "text-bad"}`}>
              {t.version ? `${t.version} (${t.source})` : t.path ? "Found, but it does not run" : "Not found"}
            </span>
            <button type="button" className={button} onClick={async () => {
              const file = await open({ multiple: false, directory: false });
              if (file) save(t.name, file);
            }}>Choose</button>
            {t.custom && <button type="button" className={button} onClick={() => save(t.name, "")}>Reset</button>}
          </div>
          {t.path && <p className="select-text break-all text-xs text-mute">{t.path}</p>}
        </div>
      ))}
      <button type="button" className={button} onClick={check}>Check again</button>
      <p role="status" className="text-mute">{message}</p>
    </fieldset>
  );
}
