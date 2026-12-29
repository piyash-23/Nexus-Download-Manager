import { useEffect, useRef } from "react";
import { bytes } from "../../lib/format";
import type { Download } from "../../types/download";

interface Props { item: Download; onOpen: () => void; onReveal: () => void; onClose: () => void }

export default function CompleteModal({ item, onOpen, onReveal, onClose }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => { if (!ref.current?.open) ref.current?.showModal(); }, []);
  const button = "rounded border border-line px-4 py-1.5 hover:bg-line";
  return (
    <dialog ref={ref} onCancel={(e) => { e.preventDefault(); onClose(); }}
      className="m-auto w-[30rem] rounded-lg border border-line bg-panel p-5 text-ink backdrop:bg-black/60">
      <h2 className="text-base font-semibold text-ok">Download complete</h2>
      <p className="mt-3 break-all font-semibold">{item.name}</p>
      <p className="text-mute">{bytes(item.size)}</p>
      <p className="mt-2 select-text break-all text-mute">{item.path}</p>
      <div className="mt-4 flex justify-end gap-2">
        <button autoFocus className={button} onClick={onClose}>Close</button>
        <button className={button} onClick={() => { onReveal(); onClose(); }}>Open Folder</button>
        <button className="rounded bg-accent px-4 py-1.5 font-semibold text-base" onClick={() => { onOpen(); onClose(); }}>Open</button>
      </div>
    </dialog>
  );
}
