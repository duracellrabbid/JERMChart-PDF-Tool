import { Copy, ExternalLink, FolderOutput } from "lucide-react";
import type { OutputMode } from "../types/pdf";

interface OutputFooterProps {
  outputMode: OutputMode;
  readyCount: number;
  hasWrittenToCustomFolder: boolean;
  onSelectBesideOriginal: () => void;
  onPickOutputFolder: () => void;
  onCopyReady: () => void;
  onOpenOutputFolder: () => void;
  isCopyingReady: boolean;
}

export function OutputFooter({
  outputMode,
  readyCount,
  hasWrittenToCustomFolder,
  onSelectBesideOriginal,
  onPickOutputFolder,
  onCopyReady,
  onOpenOutputFolder,
  isCopyingReady,
}: OutputFooterProps) {
  const isCustom = outputMode.kind === "custom_folder";

  return (
    <footer
      className="flex flex-wrap items-center justify-between gap-2 border-t px-4 py-2.5 text-[11px] shrink-0"
      style={{
        backgroundColor: "var(--surface-panel)",
        borderColor: "var(--border-subtle)",
      }}
    >
      <div className="flex flex-wrap items-center gap-3">
        <span className="font-semibold" style={{ color: "var(--text-muted)" }}>
          Output:
        </span>
        <label className="inline-flex items-center gap-1.5 cursor-pointer">
          <input
            type="radio"
            name="outputMode"
            checked={!isCustom}
            onChange={onSelectBesideOriginal}
          />
          <span>Beside original (_unlocked.pdf)</span>
        </label>
        <label className="inline-flex items-center gap-1.5 cursor-pointer">
          <input
            type="radio"
            name="outputMode"
            checked={isCustom}
            onChange={onPickOutputFolder}
          />
          <span>Custom folder</span>
        </label>
        {isCustom && (
          <button
            type="button"
            onClick={onPickOutputFolder}
            className="inline-flex max-w-[180px] items-center gap-1 truncate rounded border px-2 py-0.5 cursor-pointer"
            style={{
              borderColor: "var(--border-strong)",
              color: "var(--text-primary)",
            }}
            title={outputMode.folder}
          >
            <FolderOutput className="h-3 w-3 shrink-0" />
            <span className="truncate">{outputMode.folder}</span>
          </button>
        )}
      </div>

      <div className="flex items-center gap-2">
        {isCustom && readyCount > 0 && (
          <button
            type="button"
            disabled={isCopyingReady}
            onClick={onCopyReady}
            className="inline-flex items-center gap-1 rounded-md border px-2.5 py-1 text-[11px] font-medium cursor-pointer disabled:opacity-50"
            style={{
              borderColor: "var(--border-strong)",
              color: "var(--text-primary)",
            }}
          >
            <Copy className="h-3 w-3" />
            {isCopyingReady ? "Copying..." : `Copy Ready (${readyCount})`}
          </button>
        )}
        {isCustom && hasWrittenToCustomFolder && (
          <button
            type="button"
            onClick={onOpenOutputFolder}
            className="inline-flex items-center gap-1 rounded-md px-2.5 py-1 text-[11px] font-semibold cursor-pointer"
            style={{
              backgroundColor: "var(--accent-primary)",
              color: "var(--accent-primary-fg)",
            }}
          >
            Open Folder
            <ExternalLink className="h-3 w-3" />
          </button>
        )}
      </div>
    </footer>
  );
}
