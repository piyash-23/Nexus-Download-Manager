import ProgressBar from "../../components/ui/ProgressBar";
import { bytes, eta, percent, speed } from "../../lib/format";
import type { Download } from "../../types/download";

interface Props {
  items: Download[]; selected: string | null; compact: boolean;
  onSelect: (id: string) => void; onToggle: (id: string) => void; onRemove: (id: string) => void;
  onOpen: (path: string) => void; onReveal: (path: string) => void;
  onFolder: (id: string) => void;
}
const action = "rounded border border-line px-2 py-0.5 text-xs hover:bg-line";
export const toggleLabel = (d: Download) =>
  d.status === "downloading" || d.status === "queued" ? "Pause" : d.status === "failed" ? "Retry" : "Resume";

export default function DownloadTable({ items, selected, compact, onSelect, onToggle, onRemove, onOpen, onReveal, onFolder }: Props) {
  if (!items.length) return <p className="p-8 text-center text-mute">Nothing here. Add a URL or change the filter.</p>;
  const cell = `px-3 ${compact ? "py-1" : "py-3"}`;
  return (
    <table className="w-full table-fixed border-collapse text-left">
      <thead className="sticky top-0 bg-panel text-xs text-mute">
        <tr>
          {[["File name", ""], ["Size", "w-20"], ["Progress", "w-40"], ["Speed", "w-24"], ["ETA", "w-20"], ["Status", "w-24"], ["Actions", "w-56"]].map(([h, w]) => (
            <th key={h} className={`px-3 py-2 font-medium ${w}`}>{h}</th>
          ))}
        </tr>
      </thead>
      <tbody className="tabular-nums">
        {items.map((d) => (
          <tr key={d.id} tabIndex={0} aria-selected={selected === d.id}
            onClick={() => onSelect(d.id)} onDoubleClick={() => d.status === "completed" && onOpen(d.path)} onKeyDown={(e) => e.key === "Enter" && onSelect(d.id)}
            className={`border-b border-line ${selected === d.id ? "bg-accent/10" : "hover:bg-panel"}`}>
            <td className={`${cell} truncate`} title={d.name}>
              {d.name}
              {!compact && <div className="text-xs text-mute">{d.category}</div>}
            </td>
            <td className={cell}>{bytes(d.size)}</td>
            <td className={cell}>
              <ProgressBar value={percent(d)} status={d.status} />
              {!compact && <div className="mt-1 text-xs text-mute">{percent(d).toFixed(1)}%</div>}
            </td>
            <td className={cell}>{speed(d.speed)}</td>
            <td className={cell}>{eta(d)}</td>
            <td className={`${cell} capitalize`}>{d.status}</td>
            <td className={cell} onClick={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()} onKeyDown={(e) => e.stopPropagation()}>
              <div className="flex gap-1">
                {d.status === "completed" && <>
                  <button className={action} onClick={() => onOpen(d.path)}>Open</button>
                  <button className={action} onClick={() => onReveal(d.path)}>Open Folder</button>
                </>}
                {d.status === "failed" && <button className={action} onClick={() => onFolder(d.id)}>Open Folder</button>}
                {d.status !== "completed" && <button className={action} onClick={() => onToggle(d.id)}>{toggleLabel(d)}</button>}
                <button className={`${action} text-bad`} onClick={() => onRemove(d.id)}>
                  {d.status === "completed" ? "Remove" : "Cancel"}
                </button>
              </div>
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
