import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { OutputFooter } from "../components/OutputFooter";
import { SharedPasswordBar } from "../components/SharedPasswordBar";
import { SummaryBar } from "../components/SummaryBar";
import type { PdfQueueItem } from "../types/pdf";

const items: PdfQueueItem[] = [
  { path: "a.pdf", fileName: "a.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "ready" },
  { path: "b.pdf", fileName: "b.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "restricted" },
  { path: "c.pdf", fileName: "c.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "password_required" },
  { path: "d.pdf", fileName: "d.pdf", parentDir: "C:\\", fileSizeBytes: 100, status: "unreadable" },
];

describe("SummaryBar, SharedPasswordBar & OutputFooter", () => {
  it("renders accurate filter counts, switches tabs, and triggers Unlock All Restricted", async () => {
    const user = userEvent.setup();
    const onUnlockAll = vi.fn();
    const onFilterChange = vi.fn();
    render(
      <SummaryBar
        items={items}
        activeFilter="all"
        onFilterChange={onFilterChange}
        onUnlockAllRestricted={onUnlockAll}
        isBatchRunning={false}
      />,
    );

    expect(screen.getByRole("button", { name: /all \(4\)/i })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /needs action \(2\)/i }));
    expect(onFilterChange).toHaveBeenCalledWith("needs_action");
    await user.click(screen.getByRole("button", { name: /unlock all restricted \(1\)/i }));
    expect(onUnlockAll).toHaveBeenCalledTimes(1);
  });

  it("hides SharedPasswordBar below 2 locked files and toggles visibility + submits", async () => {
    const user = userEvent.setup();
    const onTry = vi.fn().mockResolvedValue(undefined);
    const { container, rerender } = render(
      <SharedPasswordBar lockedCount={1} onTrySharedPassword={onTry} isBatchRunning={false} />,
    );
    expect(container).toBeEmptyDOMElement();

    rerender(
      <SharedPasswordBar lockedCount={2} onTrySharedPassword={onTry} isBatchRunning={false} />,
    );
    const input = screen.getByPlaceholderText(/try one password on all locked/i);
    await user.click(screen.getByRole("button", { name: /show shared password/i }));
    expect(input).toHaveAttribute("type", "text");
    await user.click(screen.getByRole("button", { name: /hide shared password/i }));
    expect(input).toHaveAttribute("type", "password");

    fireEvent.submit(input.closest("form")!);
    expect(onTry).not.toHaveBeenCalled();
    await user.type(input, "pw123{Enter}");
    expect(onTry).toHaveBeenCalledWith("pw123");
  });

  it("shows Copy Ready button in custom folder mode when ready files exist", async () => {
    const user = userEvent.setup();
    const onCopyReady = vi.fn();
    render(
      <OutputFooter
        outputMode={{ kind: "custom_folder", folder: "C:\\RAG_Ready" }}
        readyCount={2}
        hasWrittenToCustomFolder={true}
        onSelectBesideOriginal={vi.fn()}
        onPickOutputFolder={vi.fn()}
        onCopyReady={onCopyReady}
        onOpenOutputFolder={vi.fn()}
        isCopyingReady={false}
      />,
    );

    await user.click(screen.getByRole("button", { name: /copy ready \(2\)/i }));
    expect(onCopyReady).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("button", { name: /open folder/i })).toBeInTheDocument();
  });
});
