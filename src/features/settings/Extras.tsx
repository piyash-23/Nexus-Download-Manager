import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import FolderField from "../../components/ui/FolderField";
import { categories } from "../../components/layout/Sidebar";

type Prefs = { speedLimitKbps: number; clipboard: boolean; proxy: string; dirs: Record<string, string>; maxActive: number };
const field = "w-full rounded border border-line bg-base px-3 py-1.5";

export default function Extras() {
  const [p, setP] = useState<Prefs | null>(null);
  const [msg, setMsg] = useState("");
  useEffect(() => { invoke<Prefs>("get_prefs").then(setP).catch((e) => setMsg(String(e))); }, []);
  if (!p) return <p>{msg}</p>;
  const set = (v: Partial<Prefs>) => { setP({ ...p, ...v }); setMsg(""); };
  return (
    <div className="space-y-3">
      <label className="block">Speed limit KB/s (0 = unlimited)
        <input type="number" min={0} className={field} value={p.speedLimitKbps}
          onChange={(e) => set({ speedLimitKbps: Math.max(0, Math.floor(Number(e.target.value) || 0)) })} />
      </label>
      <label className="block">Downloads at the same time (1 to 10)
        <input type="number" min={1} max={10} className={field} value={p.maxActive || 3}
          onChange={(e) => set({ maxActive: Math.min(10, Math.max(1, Math.floor(Number(e.target.value) || 1))) })} />
      </label>
      <label className="flex gap-2">
        <input type="checkbox" checked={p.clipboard} onChange={(e) => set({ clipboard: e.target.checked })} />Monitor clipboard
      </label>
      <label className="block">Proxy (restart to apply)
        <input className={field} placeholder="socks5://127.0.0.1:1080" value={p.proxy} onChange={(e) => set({ proxy: e.target.value })} />
      </label>
      {categories.map((c) => (
        <div key={c}>{c}
          <FolderField value={p.dirs[c] ?? ""} placeholder="Default" onChange={(d) => set({ dirs: { ...p.dirs, [c]: d } })} />
        </div>
      ))}
      <button className="rounded bg-accent px-4 py-1.5 text-base"
        onClick={() => invoke("set_prefs", { prefs: p }).then(() => setMsg("Saved")).catch((e) => setMsg(String(e)))}>Save</button>
      <p role="status">{msg}</p>
    </div>
  );
}