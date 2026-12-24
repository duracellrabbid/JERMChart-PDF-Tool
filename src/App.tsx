import { useCallback, useEffect, useMemo, useState } from "react";
import {
  copyReadyPdfs,
  inspectPaths,
  listenToFileDrop,
  pickFolder,
  pickOutputFolder,
  pickPdfFiles,
  revealInFolder,
  unlockBatch,
  unlockPdf,
} from "./api/tauri";
import { DragOverlay, DropZone } from "./components/DropZone";
import { FileRow } from "./components/FileRow";
import { Header } from "./components/Header";
import { OutputFooter } from "./components/OutputFooter";
import { SharedPasswordBar } from "./components/SharedPasswordBar";
import { SummaryBar } from "./components/SummaryBar";
import { useTheme } from "./hooks/useTheme";
import type { FilterTab, OutputMode, PdfQueueItem, UnlockResult } from "./types/pdf";

export function App() {
  const { theme, toggleTheme } = useTheme();
  const [items, setItems] = useState<PdfQueueItem[]>([]);
  const [activeFilter, setActiveFilter] = useState<FilterTab>("all");
  const [outputMode, setOutputMode] = useState<OutputMode>({ kind: "beside_original" });
  const [isDragging, setIsDragging] = useState(false);
  const [isBatchRunning, setIsBatchRunning] = useState(false);
  const [isCopyingReady, setIsCopyingReady] = useState(false);
  const [hasWrittenToCustomFolder, setHasWrittenToCustomFolder] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  const ingestPaths = useCallback(async (paths: string[]) => {
    if (paths.length === 0) return;
    setNotice(null);
    try {
      const result = await inspectPaths(paths);
      if (result.skippedNonPdfCount > 0) {
        const n = result.skippedNonPdfCount;
        setNotice(`Skipped ${n} non-PDF file${n === 1 ? "" : "s"}.`);
      }
      setItems((prev) => {
        const existing = new Set(prev.map((i) => i.path));
        const added: PdfQueueItem[] = result.files
          .filter((f) => !existing.has(f.path))
          .map((f) => ({ ...f }));
        return [...prev, ...added];
      });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setNotice(`Could not inspect selected files: ${msg}`);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    listenToFileDrop({
      onEnter: () => setIsDragging(true),
      onLeave: () => setIsDragging(false),
      onDrop: (paths) => void ingestPaths(paths),
    })
      .then((fn) => {
        if (cancelled) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {
        // Running outside Tauri webview (e.g., browser dev/test)
      });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [ingestPaths]);

  const applyUnlockResults = useCallback(
    (results: UnlockResult[], fromSharedPassword = false) => {
      const byPath = new Map(results.map((r) => [r.sourcePath, r]));
      const anySuccess = results.some((r) => r.ok);
      if (anySuccess && outputMode.kind === "custom_folder") {
        setHasWrittenToCustomFolder(true);
      }

      setItems((prev) =>
        prev.map((item) => {
          const res = byPath.get(item.path);
          if (!res) return item;
          if (res.ok) {
            return {
              ...item,
              status: "unlocked",
              outputPath: res.outputPath,
              isProcessing: false,
              inlineError: undefined,
              inlineErrorKind: undefined,
            };
          }
          const message =
            fromSharedPassword && res.errorKind === "wrong_password"
              ? "Didn't match shared password — enter this file's password individually."
              : res.errorMessage ?? "Failed to unlock PDF.";
          return {
            ...item,
            isProcessing: false,
            inlineError: message,
            inlineErrorKind: res.errorKind,
          };
        }),
      );
    },
    [outputMode.kind],
  );

  const handleUnlockSingle = async (path: string, password?: string) => {
    setItems((prev) =>
      prev.map((i) =>
        i.path === path
          ? { ...i, isProcessing: true, inlineError: undefined, inlineErrorKind: undefined }
          : i,
      ),
    );
    try {
      const res = await unlockPdf(path, password, outputMode);
      applyUnlockResults([res], false);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setItems((prev) =>
        prev.map((i) =>
          i.path === path
            ? {
                ...i,
                isProcessing: false,
                inlineError: `Failed to unlock PDF: ${msg}`,
                inlineErrorKind: "io_error",
              }
            : i,
        ),
      );
    }
  };

  const handleUnlockAllRestricted = async () => {
    const targets = items.filter((i) => i.status === "restricted");
    /* v8 ignore start -- CTA is only rendered when restrictedCount > 0 */
    if (targets.length === 0) return;
    /* v8 ignore stop */
    const targetPaths = new Set(targets.map((t) => t.path));
    setIsBatchRunning(true);
    setItems((prev) =>
      prev.map((i) => (targetPaths.has(i.path) ? { ...i, isProcessing: true } : i)),
    );
    try {
      const results = await unlockBatch(
        targets.map((t) => ({ sourcePath: t.path })),
        outputMode,
      );
      applyUnlockResults(results, false);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setItems((prev) =>
        prev.map((i) =>
          targetPaths.has(i.path)
            ? {
                ...i,
                isProcessing: false,
                inlineError: `Failed to unlock PDF: ${msg}`,
                inlineErrorKind: "io_error",
              }
            : i,
        ),
      );
    } finally {
      setIsBatchRunning(false);
    }
  };

  const handleTrySharedPassword = async (password: string) => {
    const targets = items.filter((i) => i.status === "password_required");
    /* v8 ignore start -- SharedPasswordBar only renders when lockedCount >= 2 */
    if (targets.length === 0) return;
    /* v8 ignore stop */
    const targetPaths = new Set(targets.map((t) => t.path));
    setIsBatchRunning(true);
    setItems((prev) =>
      prev.map((i) => (targetPaths.has(i.path) ? { ...i, isProcessing: true } : i)),
    );
    try {
      const results = await unlockBatch(
        targets.map((t) => ({ sourcePath: t.path, password })),
        outputMode,
      );
      applyUnlockResults(results, true);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setItems((prev) =>
        prev.map((i) =>
          targetPaths.has(i.path)
            ? {
                ...i,
                isProcessing: false,
                inlineError: `Failed to unlock PDF: ${msg}`,
                inlineErrorKind: "io_error",
              }
            : i,
        ),
      );
    } finally {
      setIsBatchRunning(false);
    }
  };

  const handleCopyReady = async () => {
    /* v8 ignore start -- Copy Ready button only renders in custom_folder mode with readyCount > 0 */
    if (outputMode.kind !== "custom_folder") return;
    const targets = items.filter((i) => i.status === "ready" && !i.copiedPath);
    if (targets.length === 0) return;
    /* v8 ignore stop */
    const targetPaths = new Set(targets.map((t) => t.path));
    setIsCopyingReady(true);
    try {
      const results = await copyReadyPdfs(
        targets.map((t) => t.path),
        outputMode.folder,
      );
      const byPath = new Map(results.map((r) => [r.sourcePath, r]));
      if (results.some((r) => r.ok)) setHasWrittenToCustomFolder(true);
      setItems((prev) =>
        prev.map((item) => {
          const res = byPath.get(item.path);
          if (!res) return item;
          return res.ok
            ? { ...item, copiedPath: res.outputPath, inlineError: undefined }
            : { ...item, inlineError: res.errorMessage };
        }),
      );
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setItems((prev) =>
        prev.map((item) =>
          targetPaths.has(item.path)
            ? { ...item, isProcessing: false, inlineError: `Failed to copy PDF: ${msg}` }
            : item,
        ),
      );
    } finally {
      setIsCopyingReady(false);
    }
  };

  const handlePickFiles = async () => {
    const paths = await pickPdfFiles();
    await ingestPaths(paths);
  };

  const handlePickFolder = async () => {
    const folder = await pickFolder();
    if (folder) await ingestPaths([folder]);
  };

  const handlePickOutputFolder = async () => {
    const folder = await pickOutputFolder();
    if (!folder) return;
    const isDifferent = outputMode.kind !== "custom_folder" || outputMode.folder !== folder;
    setOutputMode({ kind: "custom_folder", folder });
    if (isDifferent) {
      setHasWrittenToCustomFolder(false);
      setItems((prev) => prev.map((i) => (i.copiedPath ? { ...i, copiedPath: undefined } : i)));
    }
  };

  const filteredItems = useMemo(() => {
    switch (activeFilter) {
      case "needs_action":
        return items.filter(
          (i) => i.status === "restricted" || i.status === "password_required",
        );
      case "ready":
        return items.filter((i) => i.status === "ready" || i.status === "unlocked");
      case "errors":
        return items.filter((i) => i.status === "unreadable");
      default:
        return items;
    }
  }, [items, activeFilter]);

  const lockedCount = items.filter((i) => i.status === "password_required").length;
  const uncopiedReadyCount = items.filter((i) => i.status === "ready" && !i.copiedPath).length;

  return (
    <div className="flex h-full flex-col">
      <Header
        hasItems={items.length > 0}
        theme={theme}
        onToggleTheme={toggleTheme}
        onAddFiles={handlePickFiles}
        onClear={() => {
          setItems([]);
          setActiveFilter("all");
          setNotice(null);
          setHasWrittenToCustomFolder(false);
        }}
      />

      {items.length === 0 ? (
        <DropZone
          isDragging={isDragging}
          onPickFiles={handlePickFiles}
          onPickFolder={handlePickFolder}
        />
      ) : (
        <>
          <SummaryBar
            items={items}
            activeFilter={activeFilter}
            onFilterChange={setActiveFilter}
            onUnlockAllRestricted={handleUnlockAllRestricted}
            isBatchRunning={isBatchRunning}
          />
          <SharedPasswordBar
            lockedCount={lockedCount}
            onTrySharedPassword={handleTrySharedPassword}
            isBatchRunning={isBatchRunning}
          />
          {notice && (
            <div
              className="border-b px-4 py-1.5 text-[11px]"
              style={{
                backgroundColor: "var(--surface-card)",
                borderColor: "var(--border-subtle)",
                color: "var(--text-muted)",
              }}
            >
              {notice}
            </div>
          )}
          <main className="flex-1 overflow-y-auto">
            {filteredItems.map((item) => (
              <FileRow
                key={item.path}
                item={item}
                onUnlock={handleUnlockSingle}
                onReveal={(p) => void revealInFolder(p)}
                onRemove={(p) => setItems((prev) => prev.filter((i) => i.path !== p))}
              />
            ))}
          </main>
          <OutputFooter
            outputMode={outputMode}
            readyCount={uncopiedReadyCount}
            hasWrittenToCustomFolder={hasWrittenToCustomFolder}
            onSelectBesideOriginal={() => setOutputMode({ kind: "beside_original" })}
            onPickOutputFolder={handlePickOutputFolder}
            onCopyReady={handleCopyReady}
            onOpenOutputFolder={() => {
              /* v8 ignore start -- Open Folder button only renders in custom_folder mode */
              if (outputMode.kind === "custom_folder") {
                void revealInFolder(outputMode.folder);
              }
              /* v8 ignore stop */
            }}
            isCopyingReady={isCopyingReady}
          />
          {isDragging && <DragOverlay />}
        </>
      )}
    </div>
  );
}
