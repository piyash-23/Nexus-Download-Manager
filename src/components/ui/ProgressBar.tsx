import type { Status } from "../../types/download";

const color: Record<Status, string> = {
  downloading: "bg-accent", completed: "bg-ok", paused: "bg-warn", queued: "bg-mute", failed: "bg-bad",
};

/** IDM-style segmented bar. Segments are illustrative until the engine reports real ones. */
export default function ProgressBar({ value, status, segments = 1, tall = false }:
  { value: number; status: Status; segments?: number; tall?: boolean }) {
  return (
    <div role="progressbar" aria-valuenow={Math.round(value)} aria-valuemin={0} aria-valuemax={100}
      className={`flex gap-px overflow-hidden rounded-sm bg-line ${tall ? "h-4" : "h-2"}`}>
      {Array.from({ length: segments }, (_, i) => (
        <div key={i} className="flex-1">
          <div className={`h-full ${color[status]}`} style={{ width: `${value}%` }} />
        </div>
      ))}
    </div>
  );
}
