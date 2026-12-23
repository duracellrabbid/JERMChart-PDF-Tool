import { Unlock } from "lucide-react";
import type { FilterTab, PdfQueueItem } from "../types/pdf";

interface SummaryBarProps {
  items: PdfQueueItem[];
  activeFilter: FilterTab;
  onFilterChange: (tab: FilterTab) => void;
  onUnlockAllRestricted: () => void;
  isBatchRunning: boolean;
}

export function SummaryBar({
  items,
  activeFilter,
  onFilterChange,
  onUnlockAllRestricted,
  isBatchRunning,
}: SummaryBarProps) {
  const needsActionCount = items.filter(
    (i) => i.status === "restricted" || i.status === "password_required",
  ).length;
  const readyCount = items.filter(
    (i) => i.status === "ready" || i.status === "unlocked",
  ).length;
  const errorCount = items.filter((i) => i.status === "unreadable").length;
  const restrictedCount = items.filter((i) => i.status === "restricted").length;

  const tabs: { id: FilterTab; label: string; count: number }[] = [
    { id: "all", label: "All", count: items.length },
    { id: "needs_action", label: "Needs Action", count: needsActionCount },
    { id: "ready", label: "Ready", count: readyCount },
    { id: "errors", label: "Errors", count: errorCount },
  ];

  return (
    <div
      className="flex flex-wrap items-center justify-between gap-2 border-b px-4 py-2 shrink-0"
      style={{
        backgroundColor: "var(--surface-card)",
        borderColor: "var(--border-subtle)",
      }}
    >
      <div className="flex items-center gap-1.5">
        {tabs.map((tab) => {
          const active = activeFilter === tab.id;
          return (
            <button
              key={tab.id}
              type="button"
              onClick={() => onFilterChange(tab.id)}
              className="rounded-full px-2.5 py-1 text-[11px] font-medium tabular-nums cursor-pointer transition-colors"
              style={{
                backgroundColor: active ? "var(--surface-panel)" : "transparent",
                color: active ? "var(--text-primary)" : "var(--text-muted)",
                border: active
                  ? "1px solid var(--border-strong)"
                  : "1px solid transparent",
              }}
            >
              {tab.label} ({tab.count})
            </button>
          );
        })}
      </div>

      {restrictedCount > 0 && (
        <button
          type="button"
          disabled={isBatchRunning}
          onClick={onUnlockAllRestricted}
          className="inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-[12px] font-semibold cursor-pointer disabled:opacity-50"
          style={{
            backgroundColor: "var(--accent-primary)",
            color: "var(--accent-primary-fg)",
          }}
        >
          <Unlock className="h-3.5 w-3.5" />
          Unlock All Restricted ({restrictedCount})
        </button>
      )}
    </div>
  );
}
