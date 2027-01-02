import ProgressBar from "../../components/ui/ProgressBar";
import { bytes, eta, percent, speed } from "../../lib/format";
import type { Download } from "../../types/download";
import DownloadOptions from "./DownloadOptions";
import FailurePanel from "./FailurePanel";

export default function DetailsPanel({ item, onClose }: { item: Download; onClose: () => void }) {
  const stats = [
    ["Downloaded", `${bytes(item.downloaded)} of ${bytes(item.size)}`],
    ["Speed", speed(item.speed)],
    ["Timeleft", eta(item)],
    ["Connections", String(item.connections)],
  ];
  const rows = [
    ["Type", `${item.category} (${item.contentType ?? "unknown"})`],
    ["Source", item.url],
    ["Saved to", item.path],
  ];

  return (
    <section className="max-h-72 shrink-0 overflow-y-auto border-t border-line bg-panel p-3">
      <div className="mb-2 flex justify-between gap-3">
        <h2 className="truncate font-semibold" title={item.name}>{item.name}</h2>
        <button onClick={onClose} className="text-mute hover:text-ink">Close</button>
      </div>
      <ProgressBar value={percent(item)} status={item.status} segments={8} tall />
      {item.status === "failed" && <FailurePanel item={item} />}
      <dl className="m-0 mt-3 grid grid-cols-4 gap-2">
        {stats.map(([k, v]) => (
          <div key={k}><dt className="text-xs text-mute">{k}</dt><dd className="m-0 tabular-nums">{v}</dd></div>
        ))}
      </dl>
      <dl className="m-0 mt-3 grid grid-cols-[6rem_1fr] gap-y-1">
        {rows.map(([k, v]) => (
          <div key={k} className="contents">
            <dt className="text-mute">{k}</dt>
            <dd className="m-0 select-text truncate" title={v}>{v}</dd>
          </div>
        ))}
      </dl>
      {item.status !== "completed" && <DownloadOptions id={item.id} />}
    </section>
  );
}