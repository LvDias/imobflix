import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Card } from "../catalog";
import { holdCard, type Dropped } from "./hold-card";

// jsdom has no layout: every card is where the test says. 1184 of width makes columns of 100, and the steps are of 40.
const wide = 1184;
const card = (id: string): Card => ({ id, kind: "numbers", chart: "number", width: 3, height: 4 });
const cards = ["a", "b", "c", "d"].map(card);
const lefts: Record<string, number> = { a: 0, b: 300, c: 600, d: 900 };
let grid: HTMLElement;
let end: ReturnType<typeof vi.fn<(dropped?: Dropped) => void>>;
let frames: FrameRequestCallback[];
let width: number;
let media: string[];

const box = (id: string) => grid.querySelector<HTMLElement>(`[data-card="${id}"]`) as HTMLElement;
const send = (name: string, x = 0, y = 0, target: EventTarget = window, { pointerId = 1, isPrimary = true } = {}) => {
  target.dispatchEvent(new PointerEvent(name, { clientX: x, clientY: y, button: 0, pointerId, isPrimary, bubbles: true, cancelable: true }));
  for (const frame of frames.splice(0)) frame(0);
};
const key = (name: string) => window.dispatchEvent(new KeyboardEvent("keydown", { key: name, cancelable: true }));
const hold = (how: Partial<Parameters<typeof holdCard>[0]> = {}) => holdCard({ grid, cards, id: "a", from: { x: 20, y: 200 }, end, ...how });
const isClean = () => {
  expect(grid.children).toHaveLength(4);
  expect(grid).not.toHaveAttribute("data-held");
  for (const { id } of cards) {
    expect(box(id)).not.toHaveAttribute("data-lifted");
    expect(box(id).style.cssText).toBe("");
  }
  expect(document.documentElement.style.cursor).toBe("");
};

beforeEach(() => {
  frames = [];
  width = wide;
  media = ["(min-width: 1280px)", "(min-width: 768px)", "(prefers-reduced-motion: reduce)"];
  end = vi.fn();
  vi.stubGlobal("requestAnimationFrame", (run: FrameRequestCallback) => frames.push(run));
  vi.stubGlobal("cancelAnimationFrame", () => (frames = []));
  vi.stubGlobal("matchMedia", (query: string) => ({ matches: media.includes(query) }));
  vi.stubGlobal("scrollBy", vi.fn());
  grid = document.createElement("div");
  Object.defineProperty(grid, "clientWidth", { get: () => width });
  grid.getBoundingClientRect = () => new DOMRect(0, 0, wide, 400);
  for (const { id } of cards) {
    const each = document.createElement("section");
    each.dataset.card = id;
    each.getBoundingClientRect = () => new DOMRect(lefts[id], 0, 284, 144);
    grid.append(each);
  }
  document.body.append(grid);
});

afterEach(() => {
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

it("moves with the hand, shows the place meanwhile, and gives the new order only at the end", () => {
  hold();
  send("pointermove", 640, 200);
  expect(box("a").style.left).toBe("620px");
  expect(grid.lastElementChild).toHaveAttribute("aria-hidden", "true");
  expect(grid.lastElementChild).toHaveStyle({ order: "2" });
  expect(end).not.toHaveBeenCalled();
  send("pointerup", 640, 200);
  expect(end).toHaveBeenCalledExactlyOnceWith({ order: ["b", "c", "a", "d"], size: { width: 3, height: 4 } });
  isClean();
});

it.each([
  ["Escape", () => key("Escape")],
  ["a touch that the browser takes", () => send("pointercancel")],
  ["another window", () => send("blur")],
  ["a phone that turns", () => ((width = 700), send("resize"))],
])("gives everything back with %s", (_, stop) => {
  hold();
  send("pointermove", 640, 200);
  stop();
  expect(end).toHaveBeenCalledExactlyOnceWith(undefined);
  isClean();
  send("pointermove", 900, 200);
  send("pointerup", 900, 200);
  expect(end).toHaveBeenCalledOnce();
});

it("keeps the gesture when only the height of the window changes, as with the bar of a phone", () => {
  hold();
  send("pointermove", 640, 200);
  send("resize");
  expect(end).not.toHaveBeenCalled();
});

it.each([
  ["e", { x: 284, y: 200 }, { x: 490, y: 200 }, { width: 5, height: 4 }],
  ["s", { x: 100, y: 200 }, { x: 100, y: 320 }, { width: 3, height: 7 }],
  ["se", { x: 284, y: 200 }, { x: 590, y: 280 }, { width: 6, height: 6 }],
  ["se", { x: 284, y: 200 }, { x: -900, y: -900 }, { width: 3, height: 4 }],
  ["se", { x: 284, y: 200 }, { x: 5000, y: 5000 }, { width: 12, height: 12 }],
] as const)("pulls the side %s from %o to %o", (edge, from, to, size) => {
  hold({ edge, from });
  send("pointermove", to.x, to.y);
  send("pointerup", to.x, to.y);
  expect(end).toHaveBeenCalledExactlyOnceWith({ order: ["a", "b", "c", "d"], size });
});

it("on a phone only the height changes, and what was chosen for the computer stays", () => {
  media = [];
  hold({ edge: "se" });
  send("pointermove", 500, 280);
  send("pointerup", 500, 280);
  expect(end).toHaveBeenCalledExactlyOnceWith({ order: ["a", "b", "c", "d"], size: { width: 3, height: 6 } });
});

it.each([
  ["finger", { pointerId: 2, isPrimary: false }],
  ["pointer, as a finger beside the mouse", { pointerId: 2 }],
])("does not listen to a second %s", (_, second) => {
  hold({ pointerId: 1 });
  send("pointermove", 640, 200);
  send("pointermove", 20, 200, window, second);
  send("pointerup", 20, 200, window, second);
  send("pointercancel", 20, 200, window, second);
  expect(end).not.toHaveBeenCalled();
  expect(box("a").style.left).toBe("620px");
  send("pointerup", 640, 200);
  expect(end).toHaveBeenCalledExactlyOnceWith({ order: ["b", "c", "a", "d"], size: { width: 3, height: 4 } });
});

it("does nothing for a click", () => {
  hold();
  send("pointermove", 22, 201);
  send("pointerup", 22, 201);
  expect(end).toHaveBeenCalledExactlyOnceWith();
  isClean();
});

it("brings a new card with the mouse, and one press and pull gives its place and its size", () => {
  hold({ id: "d", carried: "loose", from: { x: 700, y: 200 } });
  send("pointermove", 30, 200);
  send("pointerup", 30, 200);
  expect(end).not.toHaveBeenCalled();
  send("pointerdown", 30, 22);
  send("pointermove", 60, 40);
  send("pointermove", 330, 142);
  send("pointerup", 330, 142);
  expect(end).toHaveBeenCalledExactlyOnceWith({ order: ["d", "a", "b", "c"], size: { width: 6, height: 7 } });
  isClean();
});

it("gives a place near the hand to a new card before the hand moves", () => {
  hold({ id: "d", carried: "loose", from: { x: 30, y: 30 } });
  expect(grid.lastElementChild).toHaveStyle({ order: "0" });
  key("Enter");
  expect(end).toHaveBeenCalledExactlyOnceWith({ order: ["d", "a", "b", "c"], size: { width: 3, height: 4 } });
});

it("puts a new card where the shadow is when the person presses a button or a key", () => {
  const button = document.body.appendChild(document.createElement("button"));
  hold({ id: "d", carried: "loose" });
  send("pointermove", 30, 200);
  send("pointerdown", 0, 0, button);
  hold({ id: "d", carried: "loose" });
  send("pointermove", 30, 200);
  key("Enter");
  const dropped = { order: ["d", "a", "b", "c"], size: { width: 3, height: 4 } };
  expect(end.mock.calls).toEqual([[dropped], [dropped]]);
  isClean();
});

it("a page that goes away only cleans", () => {
  const stop = hold();
  send("pointermove", 640, 200);
  stop(true);
  expect(end).not.toHaveBeenCalled();
  isClean();
});
