import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { open } from "@tauri-apps/plugin-dialog";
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
} from "../api/tauri";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/api/webviewWindow", () => ({ getCurrentWebviewWindow: vi.fn() }));

describe("tauri API bridge", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("forwards IPC calls with exact command names and payloads", async () => {
    await inspectPaths(["C:\\a.pdf"]);
    expect(invoke).toHaveBeenCalledWith("inspect_paths", { paths: ["C:\\a.pdf"] });

    await unlockPdf("C:\\a.pdf", "pw", { kind: "beside_original" });
    expect(invoke).toHaveBeenCalledWith("unlock_pdf", {
      sourcePath: "C:\\a.pdf",
      password: "pw",
      outputMode: { kind: "beside_original" },
    });

    await unlockBatch([{ sourcePath: "C:\\a.pdf" }], { kind: "beside_original" });
    expect(invoke).toHaveBeenCalledWith("unlock_batch", {
      requests: [{ sourcePath: "C:\\a.pdf" }],
      outputMode: { kind: "beside_original" },
    });

    await copyReadyPdfs(["C:\\a.pdf"], "C:\\out");
    expect(invoke).toHaveBeenCalledWith("copy_ready_pdfs", {
      sourcePaths: ["C:\\a.pdf"],
      targetFolder: "C:\\out",
    });

    await revealInFolder("C:\\out");
    expect(invoke).toHaveBeenCalledWith("reveal_in_folder", { path: "C:\\out" });
  });

  it("normalizes dialog picker return values", async () => {
    vi.mocked(open).mockResolvedValueOnce(null);
    expect(await pickPdfFiles()).toEqual([]);

    vi.mocked(open).mockResolvedValueOnce("C:\\single.pdf");
    expect(await pickPdfFiles()).toEqual(["C:\\single.pdf"]);

    vi.mocked(open).mockResolvedValueOnce(["C:\\a.pdf", "C:\\b.pdf"]);
    expect(await pickPdfFiles()).toEqual(["C:\\a.pdf", "C:\\b.pdf"]);

    vi.mocked(open).mockResolvedValueOnce("C:\\folder");
    expect(await pickFolder()).toBe("C:\\folder");

    vi.mocked(open).mockResolvedValueOnce(null);
    expect(await pickFolder()).toBeNull();

    vi.mocked(open).mockResolvedValueOnce("C:\\out");
    expect(await pickOutputFolder()).toBe("C:\\out");

    vi.mocked(open).mockResolvedValueOnce(null);
    expect(await pickOutputFolder()).toBeNull();
  });

  it("maps webview drag-drop events to callbacks", async () => {
    let handler: (event: { payload: { type: string; paths?: string[] } }) => void = () => {};
    const unlisten = vi.fn();
    vi.mocked(getCurrentWebviewWindow).mockReturnValue({
      onDragDropEvent: vi.fn().mockImplementation((fn) => {
        handler = fn;
        return Promise.resolve(unlisten);
      }),
    } as never);

    const onEnter = vi.fn();
    const onLeave = vi.fn();
    const onDrop = vi.fn();

    const stop = await listenToFileDrop({ onEnter, onLeave, onDrop });
    handler({ payload: { type: "enter" } });
    handler({ payload: { type: "over" } });
    expect(onEnter).toHaveBeenCalledTimes(2);

    handler({ payload: { type: "leave" } });
    expect(onLeave).toHaveBeenCalledTimes(1);

    handler({ payload: { type: "drop", paths: [] } });
    expect(onLeave).toHaveBeenCalledTimes(2);
    expect(onDrop).not.toHaveBeenCalled();

    handler({ payload: { type: "drop", paths: ["C:\\a.pdf"] } });
    expect(onLeave).toHaveBeenCalledTimes(3);
    expect(onDrop).toHaveBeenCalledWith(["C:\\a.pdf"]);

    handler({ payload: { type: "other" } });
    stop();
    expect(unlisten).toHaveBeenCalledTimes(1);
  });
});
