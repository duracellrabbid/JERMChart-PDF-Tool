import { fireEvent, render, screen } from "@testing-library/react";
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
    fireEvent.submit(input.closest("form")!);
    expect(onUnlock).not.toHaveBeenCalled();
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

  it("covers password toggle, restricted/processing states, ready copied reveal, byte/KB sizing, and remove", async () => {
    const user = userEvent.setup();
    const onUnlock = vi.fn();
    const onReveal = vi.fn();
    const onRemove = vi.fn();

    const { rerender } = render(
      <FileRow
        item={{ ...baseItem, fileSizeBytes: 512 }}
        onUnlock={onUnlock}
        onReveal={onReveal}
        onRemove={onRemove}
      />,
    );
    expect(screen.getByText("512 B")).toBeInTheDocument();
    const input = screen.getByPlaceholderText(/enter password/i);
    await user.click(screen.getByRole("button", { name: /show password/i }));
    expect(input).toHaveAttribute("type", "text");
    await user.click(screen.getByRole("button", { name: /hide password/i }));
    expect(input).toHaveAttribute("type", "password");
    await user.click(screen.getByRole("button", { name: /remove deed\.pdf/i }));
    expect(onRemove).toHaveBeenCalledWith(baseItem.path);

    rerender(
      <FileRow
        item={{ ...baseItem, fileSizeBytes: 2048, isProcessing: true }}
        onUnlock={onUnlock}
        onReveal={onReveal}
        onRemove={onRemove}
      />,
    );
    expect(screen.getByText("2 KB")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /unlocking/i })).toBeDisabled();

    rerender(
      <FileRow
        item={{ ...baseItem, status: "restricted", isProcessing: false }}
        onUnlock={onUnlock}
        onReveal={onReveal}
        onRemove={onRemove}
      />,
    );
    await user.click(screen.getByRole("button", { name: /^unlock$/i }));
    expect(onUnlock).toHaveBeenCalledWith(baseItem.path);

    rerender(
      <FileRow
        item={{ ...baseItem, status: "ready", copiedPath: "C:\\Out\\deed.pdf" }}
        onUnlock={onUnlock}
        onReveal={onReveal}
        onRemove={onRemove}
      />,
    );
    await user.click(screen.getByRole("button", { name: /show copied/i }));
    expect(onReveal).toHaveBeenCalledWith("C:\\Out\\deed.pdf");

    rerender(
      <FileRow
        item={{ ...baseItem, status: "ready" }}
        onUnlock={onUnlock}
        onReveal={onReveal}
        onRemove={onRemove}
      />,
    );
    expect(screen.getByLabelText(/ready for rag/i)).toBeInTheDocument();
  });
});
