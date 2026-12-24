import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import * as tauriApi from "../api/tauri";
import { App } from "../App";

vi.mock("../api/tauri", () => ({
  inspectPaths: vi.fn(),
  unlockPdf: vi.fn(),
  unlockBatch: vi.fn(),
  copyReadyPdfs: vi.fn(),
  revealInFolder: vi.fn(),
  pickPdfFiles: vi.fn(),
  pickFolder: vi.fn(),
  pickOutputFolder: vi.fn(),
  listenToFileDrop: vi.fn().mockResolvedValue(() => {}),
}));

describe("App end-to-end queue flows", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(tauriApi.listenToFileDrop).mockResolvedValue(() => {});
  });

  it("loads PDFs, unlocks restricted files in batch, and handles shared-password partial matches", async () => {
    const user = userEvent.setup();

    vi.mocked(tauriApi.pickPdfFiles).mockResolvedValue(["C:\\a.pdf", "C:\\b.pdf", "C:\\c.pdf"]);
    vi.mocked(tauriApi.inspectPaths).mockResolvedValue({
      skippedNonPdfCount: 1,
      files: [
        {
          path: "C:\\a.pdf",
          fileName: "a.pdf",
          parentDir: "C:\\",
          fileSizeBytes: 51200,
          status: "restricted",
        },
        {
          path: "C:\\b.pdf",
          fileName: "b.pdf",
          parentDir: "C:\\",
          fileSizeBytes: 102400,
          status: "password_required",
        },
        {
          path: "C:\\c.pdf",
          fileName: "c.pdf",
          parentDir: "C:\\",
          fileSizeBytes: 204800,
          status: "password_required",
        },
      ],
    });

    vi.mocked(tauriApi.unlockBatch)
      .mockResolvedValueOnce([
        { sourcePath: "C:\\a.pdf", ok: true, outputPath: "C:\\a_unlocked.pdf" },
      ])
      .mockResolvedValueOnce([
        { sourcePath: "C:\\b.pdf", ok: true, outputPath: "C:\\b_unlocked.pdf" },
        {
          sourcePath: "C:\\c.pdf",
          ok: false,
          errorKind: "wrong_password",
          errorMessage: "Incorrect password — please try again.",
        },
      ]);

    render(<App />);

    await user.click(screen.getByRole("button", { name: /choose pdfs/i }));

    await waitFor(() => {
      expect(screen.getByText("a.pdf")).toBeInTheDocument();
      expect(screen.getByText(/skipped 1 non-pdf file/i)).toBeInTheDocument();
    });

    // Unlock All Restricted
    await user.click(screen.getByRole("button", { name: /unlock all restricted \(1\)/i }));
    await waitFor(() => {
      expect(screen.getByText(/saved → c:\\a_unlocked\.pdf/i)).toBeInTheDocument();
    });

    // Shared password unlocks b.pdf, leaves c.pdf with a clear hint
    const sharedInput = screen.getByPlaceholderText(/try one password on all locked/i);
    await user.type(sharedInput, "shared-secret");
    await user.click(screen.getByRole("button", { name: /try on all locked/i }));

    await waitFor(() => {
      expect(screen.getByText(/saved → c:\\b_unlocked\.pdf/i)).toBeInTheDocument();
      expect(screen.getByText(/didn't match shared password/i)).toBeInTheDocument();
    });
  });

  it("clears isProcessing and displays an inline error when unlockPdf rejects", async () => {
    const user = userEvent.setup();

    vi.mocked(tauriApi.pickPdfFiles).mockResolvedValue(["C:\\locked.pdf"]);
    vi.mocked(tauriApi.inspectPaths).mockResolvedValue({
      skippedNonPdfCount: 0,
      files: [
        {
          path: "C:\\locked.pdf",
          fileName: "locked.pdf",
          parentDir: "C:\\",
          fileSizeBytes: 12345,
          status: "restricted",
        },
      ],
    });
    vi.mocked(tauriApi.unlockPdf).mockRejectedValueOnce(new Error("IPC channel closed"));

    render(<App />);

    await user.click(screen.getByRole("button", { name: /choose pdfs/i }));
    await waitFor(() => {
      expect(screen.getByText("locked.pdf")).toBeInTheDocument();
    });

    const unlockButton = screen.getByRole("button", { name: /^unlock$/i });
    await user.click(unlockButton);

    await waitFor(() => {
      expect(screen.getByText(/failed to unlock pdf: ipc channel closed/i)).toBeInTheDocument();
      expect(screen.getByRole("button", { name: /^unlock$/i })).toBeEnabled();
    });
  });

  it("clears copiedPath when switching to a different custom output folder", async () => {
    const user = userEvent.setup();

    vi.mocked(tauriApi.pickPdfFiles).mockResolvedValue(["C:\\plain.pdf"]);
    vi.mocked(tauriApi.inspectPaths).mockResolvedValue({
      skippedNonPdfCount: 0,
      files: [
        {
          path: "C:\\plain.pdf",
          fileName: "plain.pdf",
          parentDir: "C:\\",
          fileSizeBytes: 1024,
          status: "ready",
        },
      ],
    });
    vi.mocked(tauriApi.pickOutputFolder)
      .mockResolvedValueOnce("C:\\Out1")
      .mockResolvedValueOnce("C:\\Out2");
    vi.mocked(tauriApi.copyReadyPdfs).mockResolvedValueOnce([
      { sourcePath: "C:\\plain.pdf", ok: true, outputPath: "C:\\Out1\\plain.pdf" },
    ]);

    render(<App />);

    await user.click(screen.getByRole("button", { name: /choose pdfs/i }));
    await waitFor(() => {
      expect(screen.getByText("plain.pdf")).toBeInTheDocument();
    });

    // Pick first custom output folder and copy the ready PDF
    await user.click(screen.getByRole("radio", { name: /custom folder/i }));
    const copyButton = await screen.findByRole("button", { name: /copy ready \(1\)/i });
    await user.click(copyButton);

    await waitFor(() => {
      expect(screen.getByRole("button", { name: /show copied/i })).toBeInTheDocument();
    });

    // Switch to a different custom output folder -> copiedPath must clear
    await user.click(screen.getByRole("button", { name: /c:\\out1/i }));

    await waitFor(() => {
      expect(screen.queryByRole("button", { name: /show copied/i })).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: /copy ready \(1\)/i })).toBeInTheDocument();
    });
  });

  it("handles folder picking, filtering, drag-drop events, reveal, beside-original, errors, remove, and clear", async () => {
    const user = userEvent.setup();
    let dropCallbacks:
      | { onEnter: () => void; onLeave: () => void; onDrop: (paths: string[]) => void }
      | undefined;
    vi.mocked(tauriApi.listenToFileDrop).mockImplementation(async (cbs) => {
      dropCallbacks = cbs;
      return () => {};
    });

    vi.mocked(tauriApi.pickFolder).mockResolvedValueOnce("C:\\Docs");
    vi.mocked(tauriApi.inspectPaths)
      .mockResolvedValueOnce({
        skippedNonPdfCount: 2,
        files: [
          { path: "C:\\r.pdf", fileName: "r.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "ready" },
          { path: "C:\\e.pdf", fileName: "e.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "unreadable", errorMessage: "Bad PDF" },
          { path: "C:\\x.pdf", fileName: "x.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "restricted" },
        ],
      })
      .mockRejectedValueOnce(new Error("scan boom"));
    vi.mocked(tauriApi.unlockBatch).mockRejectedValueOnce(new Error("batch boom"));
    vi.mocked(tauriApi.pickOutputFolder).mockResolvedValueOnce("C:\\OutA");
    vi.mocked(tauriApi.copyReadyPdfs).mockRejectedValueOnce(new Error("copy boom"));
    vi.mocked(tauriApi.revealInFolder).mockResolvedValue(undefined);

    render(<App />);
    await user.click(screen.getByRole("button", { name: /choose folder/i }));
    await waitFor(() => expect(screen.getByText(/skipped 2 non-pdf files/i)).toBeInTheDocument());

    // Filter tabs
    await user.click(screen.getByRole("button", { name: /needs action/i }));
    expect(screen.getByText("x.pdf")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /ready \(1\)/i }));
    expect(screen.getByText("r.pdf")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /errors \(1\)/i }));
    expect(screen.getByText("e.pdf")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /all \(3\)/i }));

    // Batch unlock rejection surfaces inline error and clears processing
    await user.click(screen.getByRole("button", { name: /unlock all restricted/i }));
    await waitFor(() => expect(screen.getByText(/batch boom/i)).toBeInTheDocument());

    // Custom folder copy rejection surfaces inline error
    await user.click(screen.getByRole("radio", { name: /custom folder/i }));
    await user.click(await screen.findByRole("button", { name: /copy ready \(1\)/i }));
    await waitFor(() => expect(screen.getByText(/copy boom/i)).toBeInTheDocument());

    // Switch back to beside original
    await user.click(screen.getByRole("radio", { name: /beside original/i }));

    // Trigger drag overlay + drop error notice
    await act(async () => {
      dropCallbacks?.onEnter();
    });
    expect(screen.getByText(/drop pdfs or folders to add to queue/i)).toBeInTheDocument();
    await act(async () => {
      dropCallbacks?.onLeave();
      dropCallbacks?.onDrop(["C:\\fail.pdf"]);
    });
    await waitFor(() => expect(screen.getByText(/scan boom/i)).toBeInTheDocument());

    // Remove one file and clear queue
    await user.click(screen.getByRole("button", { name: /remove e\.pdf/i }));
    expect(screen.queryByText("e.pdf")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /clear/i }));
    expect(screen.getByText(/drop pdf files or folders here/i)).toBeInTheDocument();
  });

  it("handles open output folder, row reveal, and shared password batch rejection", async () => {
    const user = userEvent.setup();
    vi.mocked(tauriApi.pickPdfFiles).mockResolvedValue(["C:\\l1.pdf", "C:\\l2.pdf"]);
    vi.mocked(tauriApi.inspectPaths).mockResolvedValue({
      skippedNonPdfCount: 0,
      files: [
        { path: "C:\\l1.pdf", fileName: "l1.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "password_required" },
        { path: "C:\\l2.pdf", fileName: "l2.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "password_required" },
      ],
    });
    vi.mocked(tauriApi.pickOutputFolder).mockResolvedValueOnce("C:\\RAG");
    vi.mocked(tauriApi.unlockBatch)
      .mockRejectedValueOnce(new Error("shared boom"))
      .mockResolvedValueOnce([
        { sourcePath: "C:\\l1.pdf", ok: true, outputPath: "C:\\RAG\\l1_unlocked.pdf" },
        { sourcePath: "C:\\l2.pdf", ok: false, errorKind: "corrupted" },
      ]);
    vi.mocked(tauriApi.revealInFolder).mockResolvedValue(undefined);

    render(<App />);
    await user.click(screen.getByRole("button", { name: /choose pdfs/i }));
    await waitFor(() => expect(screen.getByText("l1.pdf")).toBeInTheDocument());

    await user.click(screen.getByRole("radio", { name: /custom folder/i }));
    await user.type(screen.getByPlaceholderText(/try one password on all locked/i), "pw1");
    await user.click(screen.getByRole("button", { name: /try on all locked/i }));
    await waitFor(() => expect(screen.getAllByText(/shared boom/i)).toHaveLength(2));

    await user.type(screen.getByPlaceholderText(/try one password on all locked/i), "pw2");
    await user.click(screen.getByRole("button", { name: /try on all locked/i }));
    await waitFor(() => expect(screen.getByRole("button", { name: /show in folder/i })).toBeInTheDocument());
    expect(screen.getByText(/failed to unlock pdf\./i)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /show in folder/i }));
    expect(tauriApi.revealInFolder).toHaveBeenCalledWith("C:\\RAG\\l1_unlocked.pdf");

    await user.click(screen.getByRole("button", { name: /open folder/i }));
    expect(tauriApi.revealInFolder).toHaveBeenCalledWith("C:\\RAG");
  });

  it("cancels late-resolving drag-drop listener on unmount and handles edge branches", async () => {
    const user = userEvent.setup();
    let resolveDrop!: (fn: () => void) => void;
    const unlistenSpy = vi.fn();
    vi.mocked(tauriApi.listenToFileDrop).mockReturnValueOnce(
      new Promise((resolve) => {
        resolveDrop = resolve;
      }),
    );

    const { unmount } = render(<App />);
    unmount();
    await act(async () => {
      resolveDrop(unlistenSpy);
    });
    expect(unlistenSpy).toHaveBeenCalledTimes(1);

    // Covers running outside Tauri webview (listenToFileDrop rejection)
    vi.mocked(tauriApi.listenToFileDrop).mockRejectedValueOnce(new Error("no webview"));
    const outsideMount = render(<App />);
    await waitFor(() => expect(tauriApi.listenToFileDrop).toHaveBeenCalledTimes(2));
    outsideMount.unmount();

    // Second mount: test empty/null pickers, duplicate ingestion, non-Error rejections,
    // single unlock failure with sibling item, same custom folder, and copy failure.
    vi.mocked(tauriApi.listenToFileDrop).mockResolvedValue(() => {});
    vi.mocked(tauriApi.pickPdfFiles)
      .mockResolvedValueOnce([])
      .mockResolvedValueOnce(["C:\\a.pdf", "C:\\b.pdf"])
      .mockResolvedValueOnce(["C:\\a.pdf"]);
    vi.mocked(tauriApi.pickFolder).mockResolvedValueOnce(null);
    vi.mocked(tauriApi.inspectPaths)
      .mockResolvedValueOnce({
        skippedNonPdfCount: 0,
        files: [
          { path: "C:\\a.pdf", fileName: "a.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "restricted" },
          { path: "C:\\b.pdf", fileName: "b.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "ready" },
          { path: "C:\\c.pdf", fileName: "c.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "ready" },
        ],
      })
      .mockResolvedValueOnce({
        skippedNonPdfCount: 0,
        files: [
          { path: "C:\\a.pdf", fileName: "a.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "restricted" },
        ],
      });
    vi.mocked(tauriApi.unlockPdf)
      .mockRejectedValueOnce("raw-unlock-err")
      .mockResolvedValueOnce({
        sourcePath: "C:\\a.pdf",
        ok: true,
        outputPath: "C:\\a_unlocked.pdf",
      });
    vi.mocked(tauriApi.pickOutputFolder)
      .mockResolvedValueOnce(null)
      .mockResolvedValueOnce("C:\\Same")
      .mockResolvedValueOnce("C:\\Same");
    vi.mocked(tauriApi.copyReadyPdfs).mockResolvedValueOnce([
      { sourcePath: "C:\\b.pdf", ok: false, errorMessage: "Disk full" },
    ]);

    render(<App />);
    await user.click(screen.getByRole("button", { name: /choose pdfs/i }));
    await user.click(screen.getByRole("button", { name: /choose folder/i }));
    expect(tauriApi.inspectPaths).not.toHaveBeenCalled();

    // Load 3 files, then re-add duplicate a.pdf
    await user.click(screen.getByRole("button", { name: /choose pdfs/i }));
    await waitFor(() => expect(screen.getByText("a.pdf")).toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: /add files/i }));

    // Non-Error single unlock rejection leaves sibling b.pdf/c.pdf untouched,
    // then retry succeeds via handleUnlockSingle -> applyUnlockResults.
    await user.click(screen.getByRole("button", { name: /^unlock$/i }));
    await waitFor(() => expect(screen.getByText(/raw-unlock-err/i)).toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: /^unlock$/i }));
    await waitFor(() => expect(screen.getByText(/saved → c:\\a_unlocked\.pdf/i)).toBeInTheDocument());

    // Cancel output picker, then pick C:\Same, then re-pick C:\Same
    await user.click(screen.getByRole("radio", { name: /custom folder/i }));
    await user.click(screen.getByRole("radio", { name: /custom folder/i }));
    await user.click(await screen.findByRole("button", { name: /c:\\same/i }));

    // Copy ready with partial failure (b.pdf fails, c.pdf unmatched)
    await user.click(screen.getByRole("button", { name: /copy ready \(2\)/i }));
    await waitFor(() => expect(screen.getByText(/disk full/i)).toBeInTheDocument());
  });

  it("handles non-Error rejections in batch unlock and copyReadyPdfs", async () => {
    const user = userEvent.setup();
    vi.mocked(tauriApi.listenToFileDrop).mockResolvedValue(() => {});
    vi.mocked(tauriApi.pickPdfFiles)
      .mockResolvedValueOnce(["C:\\r1.pdf", "C:\\p1.pdf", "C:\\p2.pdf", "C:\\ok.pdf"])
      .mockResolvedValueOnce(["C:\\raw-fail.pdf"]);
    vi.mocked(tauriApi.inspectPaths)
      .mockResolvedValueOnce({
        skippedNonPdfCount: 0,
        files: [
          { path: "C:\\r1.pdf", fileName: "r1.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "restricted" },
          { path: "C:\\p1.pdf", fileName: "p1.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "password_required" },
          { path: "C:\\p2.pdf", fileName: "p2.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "password_required" },
          { path: "C:\\ok.pdf", fileName: "ok.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "ready" },
        ],
      })
      .mockRejectedValueOnce("raw-scan-err");
    vi.mocked(tauriApi.unlockBatch)
      .mockRejectedValueOnce("raw-restricted-err")
      .mockRejectedValueOnce("raw-shared-err");
    vi.mocked(tauriApi.pickOutputFolder).mockResolvedValueOnce("C:\\Out");
    vi.mocked(tauriApi.copyReadyPdfs).mockRejectedValueOnce("raw-copy-err");

    render(<App />);
    await user.click(screen.getByRole("button", { name: /choose pdfs/i }));
    await waitFor(() => expect(screen.getByText("r1.pdf")).toBeInTheDocument());

    await user.click(screen.getByRole("button", { name: /add files/i }));
    await waitFor(() => expect(screen.getByText(/raw-scan-err/i)).toBeInTheDocument());

    await user.click(screen.getByRole("button", { name: /unlock all restricted/i }));
    await waitFor(() => expect(screen.getByText(/raw-restricted-err/i)).toBeInTheDocument());

    await user.type(screen.getByPlaceholderText(/try one password on all locked/i), "pw");
    await user.click(screen.getByRole("button", { name: /try on all locked/i }));
    await waitFor(() => expect(screen.getAllByText(/raw-shared-err/i)).toHaveLength(2));

    await user.click(screen.getByRole("radio", { name: /custom folder/i }));
    await user.click(await screen.findByRole("button", { name: /copy ready \(1\)/i }));
    await waitFor(() => expect(screen.getByText(/raw-copy-err/i)).toBeInTheDocument());
  });

  it("surfaces revealInFolder errors from FileRow and OutputFooter in the notice banner", async () => {
    const user = userEvent.setup();
    vi.mocked(tauriApi.pickPdfFiles).mockResolvedValueOnce(["C:\\r1.pdf"]);
    vi.mocked(tauriApi.inspectPaths).mockResolvedValueOnce({
      skippedNonPdfCount: 0,
      files: [
        { path: "C:\\r1.pdf", fileName: "r1.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "restricted" },
      ],
    });
    vi.mocked(tauriApi.pickOutputFolder).mockResolvedValueOnce("C:\\OutDir");
    vi.mocked(tauriApi.unlockBatch).mockResolvedValueOnce([
      { sourcePath: "C:\\r1.pdf", ok: true, outputPath: "C:\\OutDir\\r1_unlocked.pdf" },
    ]);
    vi.mocked(tauriApi.revealInFolder)
      .mockRejectedValueOnce(new Error("explorer crashed"))
      .mockRejectedValueOnce("raw-reveal-err");

    render(<App />);
    await user.click(screen.getByRole("button", { name: /choose pdfs/i }));
    await waitFor(() => expect(screen.getByText("r1.pdf")).toBeInTheDocument());

    await user.click(screen.getByRole("radio", { name: /custom folder/i }));
    await user.click(screen.getByRole("button", { name: /unlock all restricted/i }));
    await waitFor(() => expect(screen.getByRole("button", { name: /show in folder/i })).toBeInTheDocument());

    await user.click(screen.getByRole("button", { name: /show in folder/i }));
    await waitFor(() =>
      expect(screen.getByText(/could not open location: explorer crashed/i)).toBeInTheDocument(),
    );

    await user.click(screen.getByRole("button", { name: /open folder/i }));
    await waitFor(() =>
      expect(screen.getByText(/could not open location: raw-reveal-err/i)).toBeInTheDocument(),
    );
  });

  it("surfaces pickPdfFiles, pickFolder, and pickOutputFolder errors in the notice banner", async () => {
    const user = userEvent.setup();
    vi.mocked(tauriApi.pickPdfFiles)
      .mockRejectedValueOnce(new Error("file dialog failed"))
      .mockResolvedValueOnce(["C:\\doc.pdf"]);
    vi.mocked(tauriApi.pickFolder).mockRejectedValueOnce("raw-folder-err");
    vi.mocked(tauriApi.inspectPaths).mockResolvedValueOnce({
      skippedNonPdfCount: 0,
      files: [
        { path: "C:\\doc.pdf", fileName: "doc.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "ready" },
      ],
    });
    vi.mocked(tauriApi.pickOutputFolder).mockRejectedValueOnce(new Error("output dialog failed"));

    render(<App />);

    await user.click(screen.getByRole("button", { name: /choose pdfs/i }));
    await waitFor(() =>
      expect(screen.getByText(/could not open file picker: file dialog failed/i)).toBeInTheDocument(),
    );

    await user.click(screen.getByRole("button", { name: /choose folder/i }));
    await waitFor(() =>
      expect(screen.getByText(/could not open folder picker: raw-folder-err/i)).toBeInTheDocument(),
    );

    await user.click(screen.getByRole("button", { name: /choose pdfs/i }));
    await waitFor(() => expect(screen.getByText("doc.pdf")).toBeInTheDocument());

    await user.click(screen.getByRole("radio", { name: /custom folder/i }));
    await waitFor(() =>
      expect(screen.getByText(/could not open folder picker: output dialog failed/i)).toBeInTheDocument(),
    );
  });
});
