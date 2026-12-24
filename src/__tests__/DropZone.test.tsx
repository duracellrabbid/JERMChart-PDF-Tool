import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { DragOverlay, DropZone } from "../components/DropZone";
import { Header } from "../components/Header";

describe("Empty state DropZone & Header", () => {
  it("renders offline messaging, dragging state, overlay, and triggers file/folder pickers", async () => {
    const user = userEvent.setup();
    const onPickFiles = vi.fn();
    const onPickFolder = vi.fn();

    const { rerender } = render(
      <DropZone
        isDragging={false}
        onPickFiles={onPickFiles}
        onPickFolder={onPickFolder}
      />,
    );

    expect(screen.getByText(/drop pdf files or folders here/i)).toBeInTheDocument();
    expect(screen.getByText(/100% offline/i)).toBeInTheDocument();

    rerender(
      <DropZone
        isDragging={true}
        onPickFiles={onPickFiles}
        onPickFolder={onPickFolder}
      />,
    );

    await user.click(screen.getByRole("button", { name: /choose pdfs/i }));
    await user.click(screen.getByRole("button", { name: /choose folder/i }));

    expect(onPickFiles).toHaveBeenCalledTimes(1);
    expect(onPickFolder).toHaveBeenCalledTimes(1);

    render(<DragOverlay />);
    expect(screen.getByText(/drop pdfs or folders to add to queue/i)).toBeInTheDocument();
  });

  it("shows Add Files, Clear, and dark theme toggle in Header", async () => {
    const user = userEvent.setup();
    const onToggleTheme = vi.fn();
    const onClear = vi.fn();
    const onAddFiles = vi.fn();

    const { rerender } = render(
      <Header
        hasItems={false}
        theme="light"
        onToggleTheme={onToggleTheme}
        onAddFiles={onAddFiles}
        onClear={onClear}
      />,
    );
    expect(screen.queryByRole("button", { name: /clear/i })).not.toBeInTheDocument();

    rerender(
      <Header
        hasItems={true}
        theme="dark"
        onToggleTheme={onToggleTheme}
        onAddFiles={onAddFiles}
        onClear={onClear}
      />,
    );
    await user.click(screen.getByRole("button", { name: /add files/i }));
    await user.click(screen.getByRole("button", { name: /clear/i }));
    await user.click(screen.getByRole("button", { name: /toggle color theme/i }));
    expect(onAddFiles).toHaveBeenCalledTimes(1);
    expect(onClear).toHaveBeenCalledTimes(1);
    expect(onToggleTheme).toHaveBeenCalledTimes(1);
  });
});
