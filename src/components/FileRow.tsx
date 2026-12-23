import {
  AlertCircle,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Eye,
  EyeOff,
  FileText,
  FolderOpen,
  Lock,
  Unlock,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { PdfQueueItem, PdfStatus } from "../types/pdf";

interface FileRowProps {
  item: PdfQueueItem;
  onUnlock: (path: string, password?: string) => void;
  onReveal: (path: string) => void;
  onRemove: (path: string) => void;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

const STATUS_META: Record<PdfStatus, { label: string; colorVar: string }> = {
  ready: { label: "Ready for RAG", colorVar: "var(--status-success)" },
  restricted: { label: "Restricted (No password)", colorVar: "var(--status-warning)" },
  password_required: { label: "Password Required", colorVar: "var(--status-warning)" },
  unlocked: { label: "Unlocked", colorVar: "var(--status-success)" },
  unreadable: { label: "Unreadable", colorVar: "var(--status-danger)" },
};

export function FileRow({ item, onUnlock, onReveal, onRemove }: FileRowProps) {
  const [password, setPassword] = useState("");
  const [showPassword, setShowPassword] = useState(false);
  const [showDetails, setShowDetails] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (item.status === "unlocked") {
      setPassword("");
    }
  }, [item.status]);

  useEffect(() => {
    if (item.inlineErrorKind === "wrong_password") {
      inputRef.current?.focus();
    }
  }, [item.inlineError, item.inlineErrorKind]);

  const meta = STATUS_META[item.status];

  const handlePasswordSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!password || item.isProcessing) return;
    onUnlock(item.path, password);
  };

  return (
    <div
      className="group border-b px-4 py-3 transition-colors"
      style={{
        backgroundColor: "var(--surface-panel)",
        borderColor: "var(--border-subtle)",
      }}
    >
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 flex-1 items-start gap-2.5">
          <FileText
            className="mt-0.5 h-4 w-4 shrink-0"
            style={{ color: "var(--text-muted)" }}
          />
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <span className="truncate text-[12px] font-semibold">
                {item.fileName}
              </span>
              <span
                className="text-[11px] tabular-nums"
                style={{ color: "var(--text-dim)" }}
              >
                {formatBytes(item.fileSizeBytes)}
              </span>
              <span
                className="inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-semibold"
                style={{
                  color: meta.colorVar,
                  border: `1px solid ${meta.colorVar}`,
                }}
              >
                {item.status === "password_required" && <Lock className="h-2.5 w-2.5" />}
                {meta.label}
              </span>
            </div>

            <p
              className="mt-0.5 truncate text-[11px]"
              style={{ color: "var(--text-muted)" }}
              title={item.outputPath ?? item.parentDir}
            >
              {item.outputPath ? `Saved → ${item.outputPath}` : item.parentDir}
            </p>

            {item.status === "password_required" && (
              <form
                onSubmit={handlePasswordSubmit}
                className="mt-2 flex flex-wrap items-center gap-2"
              >
                <div className="relative">
                  <input
                    ref={inputRef}
                    type={showPassword ? "text" : "password"}
                    value={password}
                    onChange={(e) => setPassword(e.target.value)}
                    placeholder="Enter password..."
                    disabled={item.isProcessing}
                    className="w-52 rounded-md border py-1 pl-2.5 pr-7 text-[12px] outline-none"
                    style={{
                      borderColor: item.inlineError
                        ? "var(--status-danger)"
                        : "var(--border-strong)",
                      backgroundColor: "var(--surface-bg)",
                      color: "var(--text-primary)",
                    }}
                  />
                  <button
                    type="button"
                    onClick={() => setShowPassword((s) => !s)}
                    aria-label={showPassword ? "Hide password" : "Show password"}
                    className="absolute right-2 top-1/2 -translate-y-1/2 cursor-pointer"
                    style={{ color: "var(--text-dim)" }}
                  >
                    {showPassword ? (
                      <EyeOff className="h-3.5 w-3.5" />
                    ) : (
                      <Eye className="h-3.5 w-3.5" />
                    )}
                  </button>
                </div>
                <button
                  type="submit"
                  disabled={!password || item.isProcessing}
                  className="inline-flex items-center gap-1 rounded-md px-3 py-1 text-[12px] font-semibold cursor-pointer disabled:opacity-50"
                  style={{
                    backgroundColor: "var(--accent-primary)",
                    color: "var(--accent-primary-fg)",
                  }}
                >
                  <Unlock className="h-3 w-3" />
                  {item.isProcessing ? "Unlocking..." : "Unlock"}
                </button>
              </form>
            )}

            {item.inlineError && (
              <p
                className="mt-1.5 flex items-center gap-1 text-[11px] font-medium"
                style={{ color: "var(--status-danger)" }}
              >
                <AlertCircle className="h-3 w-3 shrink-0" />
                {item.inlineError}
              </p>
            )}

            {item.status === "unreadable" && item.errorMessage && (
              <div className="mt-1">
                <p className="text-[11px]" style={{ color: "var(--status-danger)" }}>
                  {item.errorMessage}
                </p>
                {item.errorDetails && showDetails && (
                  <pre
                    className="mt-1.5 overflow-x-auto rounded border p-2 text-[10px]"
                    style={{
                      backgroundColor: "var(--surface-card)",
                      borderColor: "var(--border-subtle)",
                      color: "var(--text-muted)",
                    }}
                  >
                    {item.errorDetails}
                  </pre>
                )}
              </div>
            )}
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-2">
          {item.status === "ready" && (
            item.copiedPath ? (
              <button
                type="button"
                onClick={() => onReveal(item.copiedPath!)}
                className="inline-flex items-center gap-1 rounded-md border px-2.5 py-1 text-[11px] font-medium cursor-pointer"
                style={{
                  borderColor: "var(--border-strong)",
                  color: "var(--text-primary)",
                }}
              >
                <FolderOpen className="h-3 w-3" />
                Show Copied
              </button>
            ) : (
              <CheckCircle2
                className="h-4 w-4"
                style={{ color: "var(--status-success)" }}
                aria-label="Ready for RAG"
              />
            )
          )}

          {item.status === "restricted" && (
            <button
              type="button"
              disabled={item.isProcessing}
              onClick={() => onUnlock(item.path)}
              className="inline-flex items-center gap-1 rounded-md px-3 py-1 text-[12px] font-semibold cursor-pointer disabled:opacity-50"
              style={{
                backgroundColor: "var(--accent-primary)",
                color: "var(--accent-primary-fg)",
              }}
            >
              <Unlock className="h-3 w-3" />
              {item.isProcessing ? "Unlocking..." : "Unlock"}
            </button>
          )}

          {item.status === "unlocked" && item.outputPath && (
            <button
              type="button"
              onClick={() => onReveal(item.outputPath!)}
              className="inline-flex items-center gap-1 rounded-md border px-2.5 py-1 text-[11px] font-medium cursor-pointer"
              style={{
                borderColor: "var(--border-strong)",
                color: "var(--text-primary)",
              }}
            >
              <FolderOpen className="h-3 w-3" />
              Show in Folder
            </button>
          )}

          {item.status === "unreadable" && item.errorDetails && (
            <button
              type="button"
              onClick={() => setShowDetails((d) => !d)}
              className="inline-flex items-center gap-1 rounded-md border px-2 py-1 text-[11px] cursor-pointer"
              style={{
                borderColor: "var(--border-subtle)",
                color: "var(--text-muted)",
              }}
            >
              Details
              {showDetails ? (
                <ChevronUp className="h-3 w-3" />
              ) : (
                <ChevronDown className="h-3 w-3" />
              )}
            </button>
          )}

          <button
            type="button"
            onClick={() => onRemove(item.path)}
            aria-label={`Remove ${item.fileName}`}
            className="rounded p-1 opacity-60 hover:opacity-100 cursor-pointer"
            style={{ color: "var(--text-dim)" }}
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>
    </div>
  );
}
