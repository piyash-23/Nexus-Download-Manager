import type { Category, View } from "../../types/download";

const filters: [string, View, Category | null][] = [
  ["All", "all", null],
  ["Downloading", "downloading", null],
  ["Completed", "completed", null],
  ["Failed", "failed", null],
  ["Video", "categories", "Video"],
  ["Audio", "categories", "Music"],
  ["Compressed", "categories", "Compressed"],
  ["Documents", "categories", "Documents"],
];

interface Props {
  view: View;
  category: Category | null;
  viewMode: "list" | "grid";
  onView: (v: View) => void;
  onCategory: (c: Category | null) => void;
  onViewMode: (mode: "list" | "grid") => void;
}

export default function FilterBar({
  view,
  category,
  viewMode,
  onView,
  onCategory,
  onViewMode,
}: Props) {
  return (
    <div className="flex flex-wrap items-center gap-1 border-b border-line px-3 py-2">
      {filters.map(([label, v, c]) => {
        const on = view === v && category === c;
        return (
          <button
            key={label}
            type="button"
            aria-pressed={on}
            onClick={() => {
              onView(v);
              onCategory(c);
            }}
            className={`rounded-full border px-3 py-0.5 text-xs ${
              on
                ? "border-accent text-accent"
                : "border-line text-mute hover:text-ink"
            }`}
          >
            {label}
          </button>
        );
      })}

      <div className="ml-auto flex gap-1">
        <button
          type="button"
          aria-pressed={viewMode === "list"}
          onClick={() => onViewMode("list")}
          className={`rounded px-2.5 py-0.5 text-xs ${
            viewMode === "list"
              ? "bg-accent font-semibold text-base"
              : "border border-line text-mute hover:text-ink"
          }`}
        >
          List
        </button>
        <button
          type="button"
          aria-pressed={viewMode === "grid"}
          onClick={() => onViewMode("grid")}
          className={`rounded px-2.5 py-0.5 text-xs ${
            viewMode === "grid"
              ? "bg-accent font-semibold text-base"
              : "border border-line text-mute hover:text-ink"
          }`}
        >
          Grid
        </button>
      </div>
    </div>
  );
}