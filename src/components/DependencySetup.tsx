import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Progress = {
  name: string;
  progress: number;
};

export default function DependencySetup({
  onReady,
}: {
  onReady: () => void;
}) {
  const [progress, setProgress] = useState<Progress>({
    name: "Preparing",
    progress: 0,
  });

  const [error, setError] = useState("");

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;

    async function setup() {
      try {
        unlisten = await listen<Progress>(
          "dependency-progress",
          (event) => {
            if (active) setProgress(event.payload);
          }
        );

        const ready = await invoke<boolean>(
          "get_dependency_status"
        );

        if (!active) return;

        if (ready) {
          onReady();
          return;
        }

        await invoke("install_dependencies");

        if (active) onReady();
      } catch (e) {
        if (active) setError(String(e));
      }
    }

    setup();

    return () => {
      active = false;
      unlisten?.();
    };
  }, [onReady]);

  return (
    <div className="flex h-screen items-center justify-center bg-background">
      <div className="w-full max-w-md rounded-2xl border p-8">
        <h1 className="text-2xl font-bold">
          Nexus Downloader
        </h1>

        <p className="mt-2 text-sm opacity-70">
          Preparing download environment
        </p>

        <div className="mt-8">
          <p className="font-medium">
            Installing {progress.name}
          </p>

          <div className="mt-3 h-2 overflow-hidden rounded-full bg-gray-200">
            <div
              className="h-full bg-blue-500 transition-all"
              style={{ width: `${progress.progress}%` }}
            />
          </div>

          <p className="mt-2 text-sm opacity-70">
            {progress.progress}%
          </p>
        </div>

        {error && (
          <div className="mt-5 text-sm text-red-500">
            Installation failed: {error}

            <button
              className="mt-3 block underline"
              onClick={() => window.location.reload()}
            >
              Retry
            </button>
          </div>
        )}
      </div>
    </div>
  );
}