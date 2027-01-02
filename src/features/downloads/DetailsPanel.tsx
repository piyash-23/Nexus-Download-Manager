import ProgressBar from "../../components/ui/ProgressBar";
import { bytes, eta, percent, speed } from "../../lib/format";
import type { Download } from "../../types/download";
import DownloadOptions from "./DownloadOptions";
import FailurePanel from "./FailurePanel";
import SpeedGraph from "./SpeedGraph";

export default function DetailsPanel({ item, onClose }: { item: Download; onClose: () => void }) {
  const rows = [
    ["Size", `${bytes(item.downloaded)} of ${bytes(item.size)}`], ["Speed", speed(item.speed)],
    ["ETA", eta(item)], ["Connections", String(item.connections)], ["Status", item.status],
    ["Type", `${item.category} (${item.contentType ?? "unknown"})`], ["Source URL", item.url], ["Save location", item.path],
  ];
  return (
    <section className="h-64 shrink-0 overflow-y-auto border-t border-line bg-panel p-3">
      <div className="mb-2 flex justify-between gap-3">
        <h2 className="truncate font-semibold">{item.name}</h2>
        <button onClick={onClose} className="text-mute hover:text-ink">Close</button>
      </div>
      <ProgressBar value={percent(item)} status={item.status} segments={8} tall />
      {item.status !== "completed" && <DownloadOptions id={item.id} />}
      {item.status === "failed" && <FailurePanel item={item} />}
      <div className="mt-3 grid grid-cols-[1fr_16rem] gap-4">
        <dl className="m-0 grid grid-cols-[7rem_1fr] content-start gap-y-1">
          {rows.map(([k, v]) => (
            <div key={k} className="contents">
              <dt className="text-mute">{k}</dt>
              <dd className="m-0 select-text truncate tabular-nums" title={v}>{v}</dd>
            </div>
          ))}
        </dl>
        <SpeedGraph current={item.speed} />
      </div>
    </section>
  );
}
