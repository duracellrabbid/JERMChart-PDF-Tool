import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { FileRow } from "../components/FileRow";
import type { PdfQueueItem } from "../types/pdf";

const baseItem: PdfQueueItem = {
  path: "C:\\Docs\\deed.pdf",
  fileName: "deed.pdf",
  parentDir: "C:\\Docs",
  fileSizeBytes: 2_500_000,
  status: "password_required",
};

describe("FileRow", () => {
  it("submits password on Enter and displays inline error while keeping input focused", async () => {
    const user = userEvent.setup();
    const onUnlock = vi.fn();

    const { rerender } = render(
      <FileRow
        item={baseItem}
        onUnlock={onUnlock}
        onReveal={vi.fn()}
        onRemove={vi.fn()}
      />,
    );

    const input = screen.getByPlaceholderText(/enter password/i);
    await user.type(input, "secret123{Enter}");
    expect(onUnlock).toHaveBeenCalledWith(baseItem.path, "secret123");

    rerender(
      <FileRow
        item={{
          ...baseItem,
          inlineError: "Incorrect password — please try again.",
          inlineErrorKind: "wrong_password",
        }}
        onUnlock={onUnlock}
        onReveal={vi.fn()}
        onRemove={vi.fn()}
      />,
    );
    expect(screen.getByText(/incorrect password/i)).toBeInTheDocument();
  });

  it("reveals unlocked output in folder", async () => {
    const user = userEvent.setup();
    const onReveal = vi.fn();
    render(
      <FileRow
        item={{
          ...baseItem,
          status: "unlocked",
          outputPath: "C:\\Docs\\deed_unlocked.pdf",
        }}
        onUnlock={vi.fn()}
        onReveal={onReveal}
        onRemove={vi.fn()}
      />,
    );

    await user.click(screen.getByRole("button", { name: /show in folder/i }));
    expect(onReveal).toHaveBeenCalledWith("C:\\Docs\\deed_unlocked.pdf");
  });

  it("expands technical details for unreadable PDFs", async () => {
    const user = userEvent.setup();
    render(
      <FileRow
        item={{
          ...baseItem,
          status: "unreadable",
          errorMessage: "File is damaged or not a valid PDF.",
          errorDetails: "qpdf: unable to find trailer dictionary",
        }}
        onUnlock={vi.fn()}
        onReveal={vi.fn()}
        onRemove={vi.fn()}
      />,
    );

    expect(screen.queryByText(/trailer dictionary/i)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /details/i }));
    expect(screen.getByText(/trailer dictionary/i)).toBeInTheDocument();
  });
});
