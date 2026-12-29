interface Props {
  query: string; compact: boolean;
  onQuery: (q: string) => void; onCompact: () => void; onAdd: () => void;
}

export default function TopBar({ query, compact, onQuery, onCompact, onAdd }: Props) {
  return (
    <header className="flex items-center gap-3 border-b border-line bg-panel p-3">
      <button onClick={onAdd} className="rounded bg-accent px-4 py-1.5 font-semibold text-base">+ Add URL</button>
      <input type="search" value={query} onChange={(e) => onQuery(e.target.value)}
        placeholder="Search downloads" aria-label="Search downloads"
        className="min-w-0 flex-1 rounded border border-line bg-base px-3 py-1.5" />
      <button onClick={onCompact} className="rounded border border-line px-3 py-1.5 hover:bg-line">
        {compact ? "Expanded view" : "Compact view"}
      </button>
    </header>
  );
}
