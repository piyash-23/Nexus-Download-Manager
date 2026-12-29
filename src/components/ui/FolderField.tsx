import { open } from "@tauri-apps/plugin-dialog";

export default function FolderField({ value, placeholder, onChange }:
  { value: string; placeholder: string; onChange: (dir: string) => void }) {
  const browse = async () => {
    const dir = await open({ directory: true, defaultPath: value || undefined });
    if (dir) onChange(dir);
  };
  return (
    <div className="flex gap-2">
      <input readOnly value={value} placeholder={placeholder} aria-label="Save folder" title={value}
        className="min-w-0 flex-1 rounded border border-line bg-base px-3 py-1.5" />
      {value && <button type="button" onClick={() => onChange("")} className="px-2 text-mute">Clear</button>}
      <button type="button" onClick={browse} className="rounded border border-line px-3 py-1.5 hover:bg-line">Save to...</button>
    </div>
  );
}
