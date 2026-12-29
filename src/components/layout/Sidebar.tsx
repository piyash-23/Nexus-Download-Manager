import type { Category, Download, View } from "../../types/download";

const views: [View, string][] = [
  ["all", "All Downloads"], ["downloading", "Downloading"], ["completed", "Completed"], ["queued", "Queued"],
  ["failed", "Failed"], ["categories", "Categories"], ["scheduler", "Scheduler"], ["settings", "Settings"],
];
export const categories: Category[] = ["Programs", "Video", "Music", "Documents", "Compressed"];

interface Props {
  view: View; category: Category | null; items: Download[];
  onView: (v: View) => void; onCategory: (c: Category) => void;
}

export default function Sidebar({ view, category, items, onView, onCategory }: Props) {
  const count = (v: View) =>
    v === "all" ? items.length
    : ["categories", "scheduler", "settings"].includes(v) ? null
    : items.filter((d) => d.status === v).length;
  const cls = (on: boolean) =>
    `flex w-full justify-between rounded px-3 py-1.5 text-left ${on ? "bg-accent/15 text-accent" : "text-mute hover:bg-line/50 hover:text-ink"}`;

  return (
    <nav className="w-52 shrink-0 overflow-y-auto border-r border-line bg-panel p-2">
      <div className="px-3 py-3 text-base font-semibold">Nexus Downloader</div>
      {views.map(([v, label]) => (
        <div key={v}>
          <button className={cls(view === v)} onClick={() => onView(v)}>
            <span>{label}</span><span className="tabular-nums">{count(v)}</span>
          </button>
          {v === "categories" && view === v && categories.map((c) => (
            <button key={c} className={`${cls(category === c)} pl-7`} onClick={() => onCategory(c)}>{c}</button>
          ))}
        </div>
      ))}
    </nav>
  );
}
