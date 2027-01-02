interface Props {
  urls: string[];
  onDownloadAll: () => void;
  onDismiss: () => void;
}

/** A link sent by the browser. It stays out of the way until reviewed. */
export default function CaptureCard({ urls, onDownloadAll, onDismiss }: Props) {
  const waiting = urls.length;
  const url = urls[0] ?? "";

  return (
    <aside
      role="status"
      className="fixed bottom-4 right-4 z-20 w-80 rounded-lg border border-accent bg-panel p-3 shadow-lg"
    >
      <p className="font-semibold">
        Download captured{waiting > 1 ? ` (${waiting} waiting)` : ""}
      </p>
      <p className="truncate text-xs text-mute" title={url}>
        {url}
      </p>

      <div className="mt-2 flex justify-end gap-2">
        <button
          type="button"
          onClick={onDismiss}
          className="rounded border border-line px-3 py-1"
        >
          Dismiss
        </button>
        <button
          type="button"
          onClick={onDownloadAll}
          className="rounded bg-accent px-3 py-1 font-semibold text-base"
        >
          Review
        </button>
      </div>
    </aside>
  );
}