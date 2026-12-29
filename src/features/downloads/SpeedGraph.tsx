import { speed } from "../../lib/format";

export default function SpeedGraph({ current }: { current: number }) {
  return (
    <figure className="m-0 flex min-h-32 flex-col rounded border border-line bg-base p-3">
      <figcaption className="flex justify-between text-xs text-mute">
        <span>Transfer speed</span><span className="tabular-nums text-ink">{speed(current)}</span>
      </figcaption>
      <div className="mt-2 grid flex-1 place-items-center border-b border-l border-line text-xs text-mute">
        Live graph arrives with the download engine
      </div>
    </figure>
  );
}
