import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { open } from "@tauri-apps/plugin-dialog";
import type { OutputMode, ScanResult, UnlockRequest, UnlockResult } from "../types/pdf";

export function inspectPaths(paths: string[]): Promise<ScanResult> {
  return invoke<ScanResult>("inspect_paths", { paths });
}

export function unlockPdf(
  sourcePath: string,
  password: string | undefined,
  outputMode: OutputMode,
): Promise<UnlockResult> {
  return invoke<UnlockResult>("unlock_pdf", { sourcePath, password, outputMode });
}

export function unlockBatch(
  requests: UnlockRequest[],
  outputMode: OutputMode,
): Promise<UnlockResult[]> {
  return invoke<UnlockResult[]>("unlock_batch", { requests, outputMode });
}

export function copyReadyPdfs(
  sourcePaths: string[],
  targetFolder: string,
): Promise<UnlockResult[]> {
  return invoke<UnlockResult[]>("copy_ready_pdfs", { sourcePaths, targetFolder });
}

export function revealInFolder(path: string): Promise<void> {
  return invoke<void>("reveal_in_folder", { path });
}

export async function pickPdfFiles(): Promise<string[]> {
  const selected = await open({
    multiple: true,
    filters: [{ name: "PDF Documents", extensions: ["pdf"] }],
  });
  if (!selected) return [];
  return Array.isArray(selected) ? selected : [selected];
}

export async function pickFolder(): Promise<string | null> {
  const selected = await open({ directory: true, multiple: false });
  return typeof selected === "string" ? selected : null;
}

export async function pickOutputFolder(): Promise<string | null> {
  const selected = await open({
    directory: true,
    multiple: false,
    title: "Select Output Folder for Unlocked PDFs",
  });
  return typeof selected === "string" ? selected : null;
}

export async function listenToFileDrop(callbacks: {
  onEnter: () => void;
  onLeave: () => void;
  onDrop: (paths: string[]) => void;
}): Promise<() => void> {
  const webview = getCurrentWebviewWindow();
  return webview.onDragDropEvent((event) => {
    if (event.payload.type === "enter" || event.payload.type === "over") {
      callbacks.onEnter();
    } else if (event.payload.type === "leave") {
      callbacks.onLeave();
    } else if (event.payload.type === "drop") {
      callbacks.onLeave();
      if (event.payload.paths.length > 0) {
        callbacks.onDrop(event.payload.paths);
      }
    }
  });
}
