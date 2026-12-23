import { FileUp, FolderOpen, ShieldCheck } from "lucide-react";

interface DropZoneProps {
  isDragging: boolean;
  onPickFiles: () => void;
  onPickFolder: () => void;
}

export function DropZone({ isDragging, onPickFiles, onPickFolder }: DropZoneProps) {
  return (
    <div className="flex flex-1 flex-col items-center justify-center p-6">
      <div
        className="flex w-full max-w-lg flex-col items-center justify-center rounded-xl border-2 border-dashed px-8 py-12 text-center transition-colors"
        style={{
          borderColor: isDragging ? "var(--accent-primary)" : "var(--border-strong)",
          backgroundColor: isDragging ? "var(--surface-card)" : "var(--surface-panel)",
        }}
      >
        <div
          className="mb-4 flex h-12 w-12 items-center justify-center rounded-full"
          style={{ backgroundColor: "var(--surface-card)", color: "var(--accent-primary)" }}
        >
          <FileUp className="h-6 w-6" />
        </div>
        <h2 className="text-[14px] font-semibold">Drop PDF files or folders here</h2>
        <p className="mt-1 text-[12px]" style={{ color: "var(--text-muted)" }}>
          Inspect encryption and save unlocked copies ready for RAG ingestion
        </p>

        <div className="mt-6 flex items-center gap-3">
          <button
            type="button"
            onClick={onPickFiles}
            className="inline-flex items-center gap-1.5 rounded-md px-4 py-2 text-[12px] font-semibold cursor-pointer"
            style={{
              backgroundColor: "var(--accent-primary)",
              color: "var(--accent-primary-fg)",
            }}
          >
            <FileUp className="h-3.5 w-3.5" />
            Choose PDFs
          </button>
          <button
            type="button"
            onClick={onPickFolder}
            className="inline-flex items-center gap-1.5 rounded-md border px-4 py-2 text-[12px] font-medium cursor-pointer"
            style={{
              borderColor: "var(--border-strong)",
              backgroundColor: "var(--surface-panel)",
              color: "var(--text-primary)",
            }}
          >
            <FolderOpen className="h-3.5 w-3.5" />
            Choose Folder
          </button>
        </div>
      </div>

      <p
        className="mt-5 inline-flex items-center gap-1.5 text-[11px]"
        style={{ color: "var(--text-dim)" }}
      >
        <ShieldCheck className="h-3.5 w-3.5" />
        100% offline — your PDFs and passwords never leave this device
      </p>
    </div>
  );
}

export function DragOverlay() {
  return (
    <div
      className="pointer-events-none fixed inset-0 z-50 flex items-center justify-center p-6"
      style={{ backgroundColor: "rgba(15, 23, 42, 0.35)" }}
    >
      <div
        className="flex h-full w-full flex-col items-center justify-center rounded-xl border-2 border-dashed"
        style={{
          borderColor: "var(--accent-primary)",
          backgroundColor: "var(--surface-panel)",
          opacity: 0.94,
        }}
      >
        <FileUp className="mb-2 h-8 w-8" style={{ color: "var(--accent-primary)" }} />
        <p className="text-[14px] font-semibold">Drop PDFs or folders to add to queue</p>
      </div>
    </div>
  );
}
