import { columns, fitted, leastOf, nearest, stepRem, tallest, type Layout, type Size } from "../arrange";
import type { Card } from "../catalog";
import { cardPlace, placeClass } from "./panel-card";

export type Edge = "n" | "s" | "e" | "w" | "ne" | "nw" | "se" | "sw";
export const edges: Edge[] = ["n", "s", "e", "w", "ne", "nw", "se", "sw"];
export type Point = { x: number; y: number };
export type Dropped = { order: string[]; size: Size };

const slide = { duration: 260, easing: "cubic-bezier(.2,.8,.2,1)" };
// A click is not a gesture.
const wakes = 4;
const cursors: Record<Edge, string> = { n: "ns", s: "ns", e: "ew", w: "ew", ne: "nesw", sw: "nesw", nw: "nwse", se: "nwse" };
const clamp = (value: number, least: number, most: number) => Math.max(least, Math.min(most, value));

/**
 * One gesture over the cards: the card follows the hand, a shadow shows where it will land and the others make room.
 * Nothing goes through React until it ends, so that the charts are not drawn again at each move. `end` gets where the card
 * was dropped, or nothing when the gesture was given up: Escape, a touch that the browser takes, or a page that turns.
 *
 * A `carried` card was just made. It comes with the pointer: a click puts it, and pressing and pulling also gives its size;
 * with "pressed", the button is already down, and letting go puts it. To press any button of the page puts it where the shadow
 * is, so that "Pronto" does not lose it.
 */
export function holdCard({
  grid,
  cards,
  id,
  from,
  pointerId,
  edge,
  carried,
  end,
}: {
  grid: HTMLElement;
  cards: Card[];
  id: string;
  from: Point;
  // The finger or the mouse that has it. A card that comes with the mouse takes the first one that moves.
  pointerId?: number;
  edge?: Edge;
  carried?: "loose" | "pressed";
  end: (dropped?: Dropped) => void;
}) {
  const boxes = () => new Map([...grid.querySelectorAll<HTMLElement>(":scope > [data-card]")].map((each) => [each.dataset.card ?? "", each]));
  const all = boxes();
  const held = all.get(id);
  const card = cards.find((each) => each.id === id);
  if (!held || !card) return () => {};
  const layout: Layout = window.matchMedia("(min-width: 1280px)").matches ? "free" : window.matchMedia("(min-width: 768px)").matches ? "halves" : "one";
  const isStill = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const gap = parseFloat(getComputedStyle(grid).rowGap) || 16;
  const wide = grid.clientWidth;
  const unit = { x: (wide + gap) / columns, y: (parseFloat(getComputedStyle(document.documentElement).fontSize) || 16) * stepRem };
  const least = leastOf(card);
  const others = cards.filter((each) => each !== card);
  // As they are on the screen: what is in a card may have made it taller than what was chosen.
  const sizes = others.map((each) => ({
    width: fitted(Math.max(each.width, leastOf(each).width), layout),
    height: Math.max(each.height, Math.ceil(((all.get(each.id)?.offsetHeight ?? 0) + gap) / unit.y - 0.1)),
  }));
  const chosen = { width: Math.max(card.width, least.width), height: Math.max(card.height, least.height) };
  const leastWidth = fitted(least.width, layout) * unit.x - gap;
  const leastHeight = least.height * unit.y - gap;

  const controller = new AbortController();
  const { signal } = controller;
  const sliding = new Map<HTMLElement, Animation>();
  const shadow = document.createElement("div");
  let size = chosen;
  let index = cards.indexOf(card);
  let mode: "move" | "pull" | "loose" | "pressed" = carried ?? (edge ? "pull" : "move");
  let pulled = edge;
  let isAwake = false;
  let point = from;
  let pressedAt = from;
  let frame = 0;
  let hand = pointerId;

  const inGrid = ({ x, y }: Point) => {
    const { left, top } = grid.getBoundingClientRect();
    return { x: x - left, y: y - top };
  };
  const boxOf = (element: HTMLElement) => {
    const { left, top, width, height } = element.getBoundingClientRect();
    return { ...inGrid({ x: left, y: top }), width, height };
  };
  let origin = inGrid(from);
  let start = carried ? { x: origin.x - 28, y: origin.y - 22, width: leastWidth, height: leastHeight } : boxOf(held);
  let now = start;

  /** Does `change` to the page, and lets each card slide from where it was. */
  function slideAfter(change: () => void) {
    if (isStill) return change();
    const before = new Map([...boxes().values()].map((each) => [each, boxOf(each)]));
    change();
    for (const animation of sliding.values()) animation.cancel();
    sliding.clear();
    const after = [...before].filter(([each]) => each.isConnected && !(isAwake && each === held)).map(([each, old]) => [each, old, boxOf(each)] as const);
    for (const [each, old, next] of after) {
      if (Math.abs(old.x - next.x) < 1 && Math.abs(old.y - next.y) < 1) continue;
      const fromBox = { transform: `translate(${old.x - next.x}px, ${old.y - next.y}px)` };
      const isDropped = each === held;
      const animation = each.animate?.(
        isDropped
          ? [{ ...fromBox, width: `${old.width}px`, zIndex: 20 }, { transform: "none", width: `${next.width}px`, zIndex: 20 }]
          : [fromBox, { transform: "none" }],
        slide,
      );
      if (animation) sliding.set(each, animation);
    }
  }

  function arrange() {
    sizes.forEach((_, place) => {
      const other = all.get(others[place].id);
      if (other) other.style.order = String(place < index ? place : place + 1);
    });
    shadow.style.order = String(index);
    for (const [name, value] of Object.entries(cardPlace(size))) shadow.style.setProperty(name, String(value));
  }

  function wake() {
    if (!held) return;
    isAwake = true;
    grid.dataset.held = "";
    shadow.className = `${placeClass} rounded-xl border-2 border-dashed border-ring bg-accent`;
    shadow.setAttribute("aria-hidden", "true");
    shadow.dataset.place = "";
    held.dataset.lifted = "";
    document.documentElement.style.cursor = pulled ? `${cursors[pulled]}-resize` : "grabbing";
    arrange();
    grid.append(shadow);
    draw();
  }

  /** The card, where the hand has it. What is in it may keep it taller than the hand asks. */
  function draw() {
    if (!held) return;
    Object.assign(held.style, { left: `${now.x}px`, top: `${now.y}px`, width: `${now.width}px`, height: `${now.height}px` });
  }

  function follow() {
    const { x, y } = inGrid(point);
    const [dx, dy] = [x - origin.x, y - origin.y];
    if (mode !== "pull" || !pulled) {
      now = { ...start, x: start.x + (layout === "one" ? 0 : dx), y: start.y + dy };
      return draw();
    }
    const [right, bottom] = [start.x + start.width, start.y + start.height];
    now = { ...start };
    if (layout !== "one") {
      if (pulled.includes("e")) now.width = clamp(start.width + dx, leastWidth, Math.max(leastWidth, wide - start.x));
      if (pulled.includes("w")) now.width = clamp(start.width - dx, leastWidth, right);
    }
    const height = start.height + (pulled.includes("s") ? dy : pulled.includes("n") ? -dy : 0);
    now.height = clamp(height, leastHeight, tallest * unit.y - gap);
    draw();
    now.height = held?.offsetHeight || now.height;
    if (pulled.includes("w")) now.x = right - now.width;
    if (pulled.includes("n")) now.y = bottom - now.height;
    draw();
  }

  function settle() {
    const next = { ...size };
    if (mode === "pull" && pulled) {
      if (/[ew]/.test(pulled) && layout === "free") next.width = clamp(Math.round((now.width + gap) / unit.x), least.width, columns);
      if (/[ew]/.test(pulled) && layout === "halves") {
        const isWhole = now.width > wide * 0.7;
        next.width = isWhole === chosen.width > 6 ? chosen.width : isWhole ? columns : 6;
      }
      if (/[ns]/.test(pulled)) next.height = clamp(Math.round((now.height + gap) / unit.y), least.height, tallest);
    }
    // To pull the right side or the bottom keeps the place.
    const finds = mode !== "pull" || carried || /[nw]/.test(pulled ?? "");
    const fits = { width: fitted(next.width, layout), height: next.height };
    const place = finds ? nearest(sizes, fits, now, unit, index) : index;
    if (place === index && next.width === size.width && next.height === size.height) return;
    slideAfter(() => {
      size = next;
      index = place;
      arrange();
    });
  }

  function onFrame() {
    if (!isAwake && Math.hypot(point.x - from.x, point.y - from.y) > wakes) wake();
    if (isAwake) {
      const beyond = point.y < 130 ? point.y - 130 : Math.max(0, point.y - window.innerHeight + 80);
      if (beyond) window.scrollBy(0, clamp(beyond / 5, -16, 16));
      const { x, y, width, height } = now;
      follow();
      // With many cards the search is the heavy part, and a still hand finds the same place.
      if (now.x !== x || now.y !== y || now.width !== width || now.height !== height) settle();
    }
    frame = requestAnimationFrame(onFrame);
  }

  function clean() {
    controller.abort();
    cancelAnimationFrame(frame);
    if (!isAwake || !held) return;
    isAwake = false;
    shadow.remove();
    for (const each of all.values()) each.style.order = "";
    Object.assign(held.style, { left: "", top: "", width: "", height: "" });
    delete held.dataset.lifted;
    delete grid.dataset.held;
    document.documentElement.style.cursor = "";
  }

  function finish(isDropped: boolean) {
    if (!isAwake) {
      clean();
      return end();
    }
    const order = others.map((each) => each.id);
    order.splice(index, 0, id);
    slideAfter(() => {
      clean();
      end(isDropped ? { order, size } : undefined);
    });
  }

  const listen = <Name extends keyof WindowEventMap>(name: Name, on: (event: WindowEventMap[Name]) => void) =>
    window.addEventListener(name, on, { signal, capture: true });
  // A second finger that touches the page has no say in the gesture of the first.
  const isOurs = (event: PointerEvent) => event.isPrimary && (hand ??= event.pointerId) === event.pointerId;
  listen("pointermove", (event) => {
    if (!isOurs(event)) return;
    point = { x: event.clientX, y: event.clientY };
    if (mode !== "pressed" || carried !== "loose" || Math.hypot(point.x - pressedAt.x, point.y - pressedAt.y) <= 8) return;
    // The place was given by the press; from here the hand gives the size.
    start = now;
    origin = inGrid(pressedAt);
    mode = "pull";
    pulled = "se";
    document.documentElement.style.cursor = "nwse-resize";
  });
  listen("pointerdown", (event) => {
    if (mode !== "loose" || !event.isPrimary) return;
    // It is in no hand yet: any may put it.
    hand = event.pointerId;
    const target = event.target instanceof Element ? event.target : null;
    if (event.button !== 0 || (!held.contains(target) && target?.closest("a, button, input, select, textarea"))) return finish(true);
    event.preventDefault();
    event.stopPropagation();
    point = pressedAt = { x: event.clientX, y: event.clientY };
    follow();
    mode = "pressed";
  });
  listen("pointerup", (event) => {
    if (mode === "loose" || !isOurs(event)) return;
    point = { x: event.clientX, y: event.clientY };
    if (isAwake) {
      follow();
      settle();
    }
    finish(true);
  });
  listen("pointercancel", (event) => isOurs(event) && finish(false));
  listen("blur", (event) => !(event.target instanceof Element) && mode !== "loose" && finish(false));
  listen("resize", () => grid.clientWidth !== wide && finish(false));
  listen("keydown", (event) => {
    const isGivenUp = event.key === "Escape";
    // From the keyboard, a card that came with the mouse goes where the shadow is.
    const isPut = mode === "loose" && ["Enter", " ", "Tab"].includes(event.key);
    if (!isGivenUp && !isPut) return;
    if (event.key !== "Tab") event.preventDefault();
    event.stopPropagation();
    finish(isPut);
  });
  listen("selectstart", (event) => event.preventDefault());
  if (carried) {
    wake();
    // It begins at the end of the panel: a hand that does not move has a place too.
    settle();
  }
  frame = requestAnimationFrame(onFrame);

  /** Gives it up from outside. A page that is going away only wants it clean. */
  return (isGone = false) => (signal.aborted ? undefined : isGone ? clean() : finish(false));
}
