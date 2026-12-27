import { act, render } from "@testing-library/react";
import { Activity } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FilePreview } from "./file-preview";
import { drawPdf } from "./pdf-page";
import { type LoadPreview, SavedFilePreview } from "./saved-file-preview";

vi.mock("./pdf-page", () => ({ drawPdf: vi.fn() }));

const pdf = () => new File(["%PDF"], "", { type: "application/pdf" });
const isDrawn = (container: HTMLElement) => container.querySelector("canvas:not(.hidden)") !== null;
const settle = () => act(() => vi.advanceTimersByTimeAsync(0));

// What the browser says about each box that is watched.
const watched = new Map<Element, (isIntersecting: boolean) => void>();
const see = (container: HTMLElement, isSeen: boolean) =>
  act(async () => {
    watched.get(container.firstElementChild!)?.(isSeen);
    await vi.advanceTimersByTimeAsync(0);
  });

/** A download that waits for the test. */
function held() {
  const { promise, resolve, reject } = Promise.withResolvers<File>();
  return { load: vi.fn<LoadPreview>(() => promise), arrive: () => resolve(pdf()), refuse: () => reject(new Error("429")) };
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.mocked(drawPdf).mockReset().mockResolvedValue();
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      box?: Element;
      constructor(readonly tell: (entries: { isIntersecting: boolean }[]) => void) {}
      observe(box: Element) {
        this.box = box;
        watched.set(box, (isIntersecting) => this.tell([{ isIntersecting }]));
      }
      disconnect() {
        if (this.box) watched.delete(this.box);
      }
    },
  );
});

afterEach(async () => {
  watched.clear();
  await vi.runAllTimersAsync();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("SavedFilePreview", () => {
  it("asks for nothing until it is seen, and then draws it once", async () => {
    const load = vi.fn(async () => pdf());
    const { container } = render(<SavedFilePreview load={load} />);
    await see(container, false);
    expect(load).not.toHaveBeenCalled();
    await see(container, true);
    expect(isDrawn(container)).toBe(true);
    await see(container, false);
    await see(container, true);
    expect(load).toHaveBeenCalledTimes(1);
  });

  it("keeps the icon after a refusal, and does not ask again", async () => {
    const load = vi.fn(() => Promise.reject(new Error("429")));
    const { container } = render(<SavedFilePreview load={load} />);
    await see(container, true);
    await see(container, false);
    await see(container, true);
    expect(isDrawn(container)).toBe(false);
    expect(container.querySelector("svg")).not.toBeNull();
    expect(load).toHaveBeenCalledTimes(1);
  });

  it("brings two at a time, and one that is no longer seen leaves the line", async () => {
    const files = [held(), held(), held(), held()];
    const boxes = files.map(({ load }) => render(<SavedFilePreview load={load} />).container);
    for (const box of boxes) await see(box, true);
    expect(files.map(({ load }) => load.mock.calls.length)).toEqual([1, 1, 0, 0]);
    await see(boxes[2], false);
    files[0].arrive();
    await settle();
    expect(files.map(({ load }) => load.mock.calls.length)).toEqual([1, 1, 0, 1]);
    files[1].refuse();
    files[3].arrive();
    await see(boxes[2], true);
    expect(files[2].load).toHaveBeenCalledTimes(1);
    files[2].arrive();
    await settle();
    expect(boxes.map(isDrawn)).toEqual([true, false, true, true]);
  });

  it("draws one at a time, for 3 seconds at most", async () => {
    const signals: AbortSignal[] = [];
    vi.mocked(drawPdf).mockImplementation((_file, _canvas, signal) => {
      signals.push(signal);
      return new Promise((_resolve, reject) => signal.addEventListener("abort", () => reject(signal.reason)));
    });
    // The clock of AbortSignal.timeout is not the one of the test.
    vi.spyOn(AbortSignal, "timeout").mockImplementation((wait) => {
      const stopping = new AbortController();
      setTimeout(() => stopping.abort(), wait);
      return stopping.signal;
    });
    for (let count = 0; count < 2; count += 1) {
      await see(render(<SavedFilePreview load={async () => pdf()} />).container, true);
    }
    expect(signals).toHaveLength(1);
    await act(() => vi.advanceTimersByTimeAsync(2_999));
    expect(signals[0].aborted).toBe(false);
    await act(() => vi.advanceTimersByTimeAsync(1));
    expect(signals[0].aborted).toBe(true);
    expect(signals).toHaveLength(2);
    vi.mocked(AbortSignal.timeout).mockRestore();
  });

  it("waits for the file that was just chosen, which is drawn in the same line", async () => {
    const chosen = Promise.withResolvers<void>();
    vi.mocked(drawPdf).mockReturnValueOnce(chosen.promise);
    render(<FilePreview file={pdf()} />);
    await settle();
    const { container } = render(<SavedFilePreview load={async () => pdf()} />);
    await see(container, true);
    expect(drawPdf).toHaveBeenCalledTimes(1);
    chosen.resolve();
    await settle();
    expect(drawPdf).toHaveBeenCalledTimes(2);
    expect(isDrawn(container)).toBe(true);
  });

  it("gives up what is on its way when the page is left, and asks again when it is back", async () => {
    const file = held();
    const at = (mode: "visible" | "hidden") => (
      <Activity mode={mode}>
        <SavedFilePreview load={file.load} />
      </Activity>
    );
    const { container, rerender } = render(at("visible"));
    await see(container, true);
    await act(async () => rerender(at("hidden")));
    expect(file.load.mock.calls[0][0].aborted).toBe(true);
    file.refuse();
    await settle();
    file.load.mockResolvedValue(pdf());
    await act(async () => rerender(at("visible")));
    await see(container, true);
    expect(file.load).toHaveBeenCalledTimes(2);
    expect(isDrawn(container)).toBe(true);
    await act(async () => rerender(at("hidden")));
    await act(async () => rerender(at("visible")));
    await see(container, true);
    expect(file.load).toHaveBeenCalledTimes(2);
  });
});
