import { act, render, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FilePreview } from "./file-preview";
import { drawPdf } from "./pdf-page";

vi.mock("./pdf-page", () => ({ drawPdf: vi.fn() }));

const pdf = (name = "a.pdf") => new File(["%PDF"], name, { type: "application/pdf" });
const isDrawn = (container: HTMLElement) => container.querySelector("canvas:not(.hidden)") !== null;
const hasIcon = (container: HTMLElement) => container.querySelector("svg") !== null;

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  Reflect.deleteProperty(URL, "createObjectURL");
  Reflect.deleteProperty(URL, "revokeObjectURL");
});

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

  it.each([
    [5_000, true],
    [5_001, false],
  ])("opens a photo of %i by 5,000 points: %s", async (width, opens) => {
    const open = vi.fn(async () => ({ width, height: 5_000, close: () => {} }));
    const release = vi.fn();
    vi.stubGlobal("createImageBitmap", open);
    vi.stubGlobal(
      "Image",
      class {
        onload = () => {};
        naturalWidth = width;
        naturalHeight = 5_000;
        set src(_address: string) {
          queueMicrotask(() => this.onload());
        }
      },
    );
    Object.assign(URL, { createObjectURL: () => "blob:foto", revokeObjectURL: release });
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
    const { container } = render(<FilePreview file={new File(["foto"], "foto.png", { type: "image/png" })} />);
    await waitFor(() => expect(release).toHaveBeenCalledWith("blob:foto"));
    await act(async () => {});
    expect(open).toHaveBeenCalledTimes(opens ? 1 : 0);
    expect(isDrawn(container)).toBe(opens);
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
