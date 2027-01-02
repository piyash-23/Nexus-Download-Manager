import { useCallback, useEffect, useState } from "react";
import { ipc } from "./lib/ipc";
import Sidebar from "./components/layout/Sidebar";
import TopBar from "./components/layout/TopBar";
import AddUrlModal from "./features/downloads/AddUrlModal";
import CompleteModal from "./features/downloads/CompleteModal";
import SettingsPanel from "./features/settings/SettingsPanel";
import DetailsPanel from "./features/downloads/DetailsPanel";
import DownloadTable from "./features/downloads/DownloadTable";
import Placeholder from "./features/settings/Placeholder";
import { useDownloads } from "./hooks/useDownloads";
import type { Category, View } from "./types/download";
import DependencySetup from "./components/DependencySetup";
import  FilterBar  from "./components/layout/FilterBar";
import  DownloadGrid  from "./features/downloads/DownloadGrid";
import  CaptureCard  from "./features/downloads/CaptureCard";

function MainApp() {
  const {
    items,
    toggle,
    remove,
    add,
    notice,
    clearNotice,
    finished,
    dismissFinished,
    open,
    reveal,
    openFolderFor,
  } = useDownloads();

  const [view, setView] = useState<View>("all");
  const [category, setCategory] = useState<Category | null>(null);
  const [query, setQuery] = useState("");
  const [compact, setCompact] = useState(false);
  const [viewMode, setViewMode] = useState<"list" | "grid">("list");
  const [adding, setAdding] = useState(false);
  const [links, setLinks] = useState<string[]>([]);
  const [selected, setSelected] = useState<string | null>("1");

  const link = links[0] ?? "";

  useEffect(() => {
    const sub = ipc.onBridgeAdd((url) => {
      setLinks((prev) => (prev.includes(url) ? prev : [...prev, url]));
      setAdding(true);
    });
    return () => {
      sub.then((off) => off());
    };
  }, []);

  const visible = items.filter(
    (d) =>
      (view === "all" ||
        (view === "categories"
          ? !category || d.category === category
          : d.status === view)) &&
      d.name.toLowerCase().includes(query.toLowerCase())
  );

  const current = visible.find((d) => d.id === selected);
  const page = view === "scheduler" || view === "settings";

  const handleCloseModal = () => {
    setLinks((prev) => prev.slice(1));
    setAdding(links.length > 1);
  };

  return (
    <div className="flex h-screen">
      <Sidebar
        view={view}
        category={category}
        items={items}
        onView={(v) => {
          setView(v);
          setCategory(null);
        }}
        onCategory={setCategory}
      />

      <main className="flex min-w-0 flex-1 flex-col">
        <TopBar
          query={query}
          compact={compact}
          onQuery={setQuery}
          onCompact={() => setCompact((c) => !c)}
          onAdd={() => setAdding(true)}
        />

        {notice && (
          <button
            type="button"
            role="alert"
            onClick={clearNotice}
            className="bg-bad/15 px-3 py-2 text-left text-bad"
          >
            {notice} (click to dismiss)
          </button>
        )}

        {!page && (
          <FilterBar
            view={view}
            category={category}
            viewMode={viewMode}
            onView={(v) => {
              setView(v);
              setCategory(null);
            }}
            onCategory={setCategory}
            onViewMode={setViewMode}
          />
        )}

        <div className="min-h-0 flex-1 overflow-auto">
          {view === "settings" ? (
            <SettingsPanel />
          ) : page ? (
            <Placeholder title={view} />
          ) : viewMode === "grid" ? (
            <DownloadGrid
              items={visible}
              selected={selected}
              onSelect={setSelected}
              onToggle={toggle}
              onRemove={remove}
              onOpen={open}
              onReveal={reveal}
              onFolder={openFolderFor}
            />
          ) : (
            <div className="min-w-[46rem]">
              <DownloadTable
                items={visible}
                selected={selected}
                compact={compact}
                onSelect={setSelected}
                onToggle={toggle}
                onRemove={remove}
                onOpen={open}
                onReveal={reveal}
                onFolder={openFolderFor}
              />
            </div>
          )}
        </div>

        {!page && current && (
          <DetailsPanel item={current} onClose={() => setSelected(null)} />
        )}
      </main>

      {links.length > 0 && !adding && (
        <CaptureCard
          urls={links}
          onDownloadAll={() => setAdding(true)}
          onDismiss={() => setLinks([])}
        />
      )}

      {finished && (
        <CompleteModal
          key={finished.id}
          item={finished}
          onClose={dismissFinished}
          onOpen={() => open(finished.path)}
          onReveal={() => reveal(finished.path)}
        />
      )}

     {adding && (
        <AddUrlModal
          key={link}
          initialUrl={link}
          onClose={handleCloseModal}
          onAdd={(u, c, h, f, m) => {
            add(u, c, h, f, m).then((id) => id && setSelected(id));
            setView("all");
            setQuery("");
          }}
          onQueued={(ids) => {
            if (ids[0]) setSelected(ids[0]);
            setView("all");
            setQuery("");
          }}
        />
      )}
    </div>
  );
}

export default function App() {
  const [ready, setReady] = useState(false);

  const onReady = useCallback(() => {
    setReady(true);
  }, []);

  if (!ready) {
    return <DependencySetup onReady={onReady} />;
  }

  return <MainApp />;
}