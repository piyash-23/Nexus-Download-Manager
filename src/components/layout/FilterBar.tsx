import type { Category, View } from "../../types/download";

const filters: [string, View, Category | null][] = [
  ["All", "all", null], ["Downloading", "downloading", null], ["Completed", "completed", null], ["Failed", "failed", null],
  ["Video", "categories", "Video"], ["Audio", "categories", "Music"],
  ["Compressed", "categories", "Compressed"], ["Documents", "categories", "Documents"],
];

interface Props {
  view: View; category: Category | null; grid: boolean;
  onPick: (v: View, c: Category | null) => void; onGrid: () => void;
}

export default function FilterBar({ view, category, grid, onPick, onGrid }: Props) {
  return (
    <div className="flex flex-wrap items-center gap-1 border-b border-line px-3 py-2">
      {filters.map(([label, v, c]) => {
        const on = view === v && category === c;
        return (
          <button key={label} aria-pressed={on} onClick={() => onPick(v, c)}
            className={`rounded-full border px-3 py-0.5 text-xs ${on ? "border-accent text-accent" : "border-line text-mute hover:text-ink"}`}>
            {label}
          </button>
        );
      })}
      <button onClick={onGrid} className="ml-auto rounded border border-line px-3 py-0.5 text-xs hover:bg-line">
        {grid ? "List view" : "Grid view"}
      </button>
    </div>
  );
}