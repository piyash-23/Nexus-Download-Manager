import ProgressBar from "../../components/ui/ProgressBar";
import { bytes, eta, percent, speed } from "../../lib/format";
import type { Download } from "../../types/download";
import { toggleLabel } from "./DownloadTable";

interface Props {
  items: Download[]; selected: string | null;
  onSelect: (id: string) => void; onToggle: (id: string) => void; onRemove: (id: string) => void;
  onOpen: (path: string) => void; onReveal: (path: string) => void; onFolder: (id: string) => void;
}
const action = "rounded border border-line px-2 py-0.5 text-xs hover:bg-line";

export default function DownloadGrid({ items, selected, onSelect, onToggle, onRemove, onOpen, onReveal, onFolder }: Props) {
  if (!items.length) return <p className="p-8 text-center text-mute">Nothing here. Add a URL or change the filter.</p>;
  return (
    <ul className="grid grid-cols-[repeat(auto-fill,minmax(15rem,1fr))] gap-3 p-3">
      {items.map((d) => (
        <li key={d.id} tabIndex={0} onClick={() => onSelect(d.id)} onKeyDown={(e) => e.key === "Enter" && onSelect(d.id)}
          onDoubleClick={() => d.status === "completed" && onOpen(d.path)}
          className={`rounded-lg border bg-panel p-3 ${selected === d.id ? "border-accent" : "border-line"}`}>
          <p className="truncate font-semibold" title={d.name}>{d.name}</p>
          <p className="mb-2 text-xs text-mute">{d.category} · {bytes(d.size)} · <span className="capitalize">{d.status}</span></p>

          <ProgressBar value={percent(d)} status={d.status} />
          <p className="mt-1 text-xs tabular-nums text-mute">{percent(d).toFixed(0)}% · {speed(d.speed)} · {eta(d)}</p>
          <div className="mt-2 flex flex-wrap gap-1" onClick={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}
            onKeyDown={(e) => e.stopPropagation()}>
            {d.status === "completed" && <>
              <button className={action} onClick={() => onOpen(d.path)}>Open</button>
              <button className={action} onClick={() => onReveal(d.path)}>Open Folder</button>
            </>}
            {d.status === "failed" && <button className={action} onClick={() => onFolder(d.id)}>Open Folder</button>}
            {d.status !== "completed" && <button className={action} onClick={() => onToggle(d.id)}>{toggleLabel(d)}</button>}
            <button className={`${action} text-bad`} onClick={() => onRemove(d.id)}>{d.status === "completed" ? "Remove" : "Cancel"}</button>
          </div>
        </li>
      ))}
    </ul>
  );
}