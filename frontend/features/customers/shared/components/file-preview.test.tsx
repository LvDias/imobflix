import { act, render, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FilePreview } from "./file-preview";
import { drawPdf } from "./pdf-page";

vi.mock("./pdf-page", () => ({ drawPdf: vi.fn() }));

const pdf = (name = "a.pdf") => new File(["%PDF"], name, { type: "application/pdf" });
const isDrawn = (container: HTMLElement) => container.querySelector("canvas:not(.hidden)") !== null;
const hasIcon = (container: HTMLElement) => container.querySelector("svg") !== null;

afterEach(() => vi.useRealTimers());

describe("FilePreview", () => {
  it("has only the icon without a file", () => {
    const { container } = render(<FilePreview />);
    expect(hasIcon(container)).toBe(true);
    expect(container.querySelector("canvas")).toBeNull();
  });

  it("changes the icon for the page when it is drawn", async () => {
    vi.mocked(drawPdf).mockResolvedValueOnce();
    const { container } = render(<FilePreview file={pdf()} />);
    await waitFor(() => expect(isDrawn(container)).toBe(true));
    expect(hasIcon(container)).toBe(false);
  });

  it("keeps the icon when the page cannot be drawn", async () => {
    vi.mocked(drawPdf).mockRejectedValueOnce(new Error("senha"));
    const { container } = render(<FilePreview file={pdf()} />);
    await waitFor(() => expect(drawPdf).toHaveBeenCalled());
    await act(async () => {});
    expect(isDrawn(container)).toBe(false);
    expect(hasIcon(container)).toBe(true);
  });

  it("gives up after 10 seconds, and when it leaves the screen", async () => {
    vi.useFakeTimers();
    const signals: AbortSignal[] = [];
    vi.mocked(drawPdf).mockImplementation((_file, _canvas, signal) => {
      signals.push(signal);
      return new Promise(() => {});
    });
    const { container, unmount } = render(<FilePreview file={pdf()} />);
    await act(() => vi.advanceTimersByTimeAsync(9_999));
    expect(signals[0].aborted).toBe(false);
    await act(() => vi.advanceTimersByTimeAsync(1));
    expect(signals[0].aborted).toBe(true);
    expect(hasIcon(container)).toBe(true);
    unmount();
    const second = render(<FilePreview file={pdf("b.pdf")} />);
    await act(() => vi.advanceTimersByTimeAsync(1));
    second.unmount();
    expect(signals[1].aborted).toBe(true);
  });
});
