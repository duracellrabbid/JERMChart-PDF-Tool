import { render, screen, waitFor } from "@testing-library/react";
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
});
