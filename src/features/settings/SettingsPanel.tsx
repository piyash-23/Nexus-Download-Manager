import { useEffect, useState } from "react";
import FolderField from "../../components/ui/FolderField";
import { ipc } from "../../lib/ipc";
import Extras from "./Extras";
import ToolSettings from "./ToolSettings";
import  YtdlpUpdate  from "./YtdlpUpdate";

export default function SettingsPanel() {
  const [dir, setDir] = useState("");
  const [message, setMessage] = useState("");
  const [token, setToken] = useState("");
  useEffect(() => { ipc.bridgeToken().then(setToken).catch((e) => setMessage(String(e))); }, []);
  useEffect(() => { ipc.getDefaultFolder().then((d) => setDir(d ?? "")).catch((e) => setMessage(String(e))); }, []);

  const change = (next: string) => {
    ipc.setDefaultFolder(next || null)
      .then(() => { setDir(next); setMessage("Saved"); })
      .catch((e) => setMessage(String(e)));
  };

  return (
    <div className="max-w-2xl space-y-3 p-6">
      <h1 className="text-lg font-semibold">Settings</h1>
      <p>Default download folder</p>
      <FolderField value={dir} placeholder="Downloads, sorted by category" onChange={change} />
       <Extras />
      <ToolSettings />
      <YtdlpUpdate />
      <p>Browser extension token</p>
      <input readOnly value={token} aria-label="Browser extension token" onFocus={(e) => e.target.select()}
        className="w-full select-text rounded border border-line bg-base px-3 py-1.5 font-mono" />
      <p role="status" className="text-mute">{message}</p>
    </div>
  );
}
