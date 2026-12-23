import { FileKey2, Moon, Plus, Sun, Trash2 } from "lucide-react";

interface HeaderProps {
  hasItems: boolean;
  theme: "light" | "dark";
  onToggleTheme: () => void;
  onAddFiles: () => void;
  onClear: () => void;
}

export function Header({
  hasItems,
  theme,
  onToggleTheme,
  onAddFiles,
  onClear,
}: HeaderProps) {
  return (
    <header
      className="flex items-center justify-between px-4 py-2.5 border-b shrink-0"
      style={{
        backgroundColor: "var(--surface-panel)",
        borderColor: "var(--border-subtle)",
      }}
    >
      <div className="flex items-center gap-2">
        <span
          className="flex h-7 w-7 items-center justify-center rounded-md"
          style={{
            backgroundColor: "var(--accent-primary)",
            color: "var(--accent-primary-fg)",
          }}
        >
          <FileKey2 className="h-4 w-4" />
        </span>
        <div>
          <h1 className="text-[14px] font-bold leading-tight tracking-tight">
            JERMChart PDF Tool
          </h1>
          <p className="text-[11px]" style={{ color: "var(--text-muted)" }}>
            Prepare PDFs for RAG ingestion
          </p>
        </div>
      </div>

      <div className="flex items-center gap-2">
        {hasItems && (
          <>
            <button
              type="button"
              onClick={onAddFiles}
              className="inline-flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-[12px] font-medium cursor-pointer transition-colors"
              style={{
                borderColor: "var(--border-strong)",
                backgroundColor: "var(--surface-panel)",
                color: "var(--text-primary)",
              }}
            >
              <Plus className="h-3.5 w-3.5" />
              Add Files
            </button>
            <button
              type="button"
              onClick={onClear}
              className="inline-flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-[12px] font-medium cursor-pointer transition-colors"
              style={{
                borderColor: "var(--border-subtle)",
                color: "var(--text-muted)",
              }}
            >
              <Trash2 className="h-3.5 w-3.5" />
              Clear
            </button>
          </>
        )}
        <button
          type="button"
          onClick={onToggleTheme}
          aria-label="Toggle color theme"
          className="flex h-7 w-7 items-center justify-center rounded-md border cursor-pointer"
          style={{
            borderColor: "var(--border-subtle)",
            color: "var(--text-muted)",
          }}
        >
          {theme === "light" ? <Moon className="h-3.5 w-3.5" /> : <Sun className="h-3.5 w-3.5" />}
        </button>
      </div>
    </header>
  );
}
