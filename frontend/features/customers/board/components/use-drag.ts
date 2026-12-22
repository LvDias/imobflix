import { useEffect, useEffectEvent, useRef, useState } from "react";
import { sameSpot, type Spot } from "./moves";
import type { DealCard } from "../api/use-deals";

export type Drag = {
  deal: DealCard;
  from: Spot;
  target: Spot;
  overlay?: { left: number; top: number; width: number };
};
type Press = { deal: DealCard; card: HTMLElement; x: number; y: number; touch: boolean };
type Point = { x: number; y: number };

const moveToStart = 8;
const longPress = 250;
const edge = 72;
const scrollStep = 12;

function edgeStep(position: number, start: number, end: number) {
  if (position < start + edge) return -scrollStep;
  return position > end - edge ? scrollStep : 0;
}

function swallowClick() {
  const stop = (event: MouseEvent) => {
    event.preventDefault();
    event.stopPropagation();
  };
  window.addEventListener("click", stop, { capture: true, once: true });
  setTimeout(() => window.removeEventListener("click", stop, { capture: true }));
}

function spotUnder(area: HTMLElement, dealId: string, { x, y }: Point): Spot | undefined {
  const bounds = area.getBoundingClientRect();
  const inside = Math.min(Math.max(x, bounds.left), bounds.right);
  const column = [...area.querySelectorAll<HTMLElement>("[data-stage]")].find((element) => {
    const { left, right } = element.getBoundingClientRect();
    return inside >= left && inside <= right;
  });
  if (!column?.dataset.stage) return;
  const above = [...column.querySelectorAll<HTMLElement>("[data-deal]")].filter((card) => {
    const { top, height } = card.getBoundingClientRect();
    return card.dataset.deal !== dealId && top + height / 2 < y;
  });
  return { stageId: column.dataset.stage, index: above.length };
}

function scrollNearEdge(area: HTMLElement, stageId: string, { x, y }: Point) {
  const { left, right } = area.getBoundingClientRect();
  area.scrollLeft += edgeStep(x, left, right);
  const list = area.querySelector<HTMLElement>(`[data-stage="${stageId}"] ul`);
  if (list && list.scrollHeight > list.clientHeight && getComputedStyle(list).overflowY === "auto") {
    const { top, bottom } = list.getBoundingClientRect();
    list.scrollTop += edgeStep(y, top, bottom);
  } else if (document.documentElement.scrollHeight > window.innerHeight) {
    window.scrollBy(0, edgeStep(y, 0, window.innerHeight));
  }
}

export function useDrag({
  viewRef,
  areaRef,
  locate,
  onLift,
  onRelease,
  onCancel,
}: {
  viewRef: React.RefObject<HTMLElement | null>;
  areaRef: React.RefObject<HTMLElement | null>;
  locate: (dealId: string) => Spot | undefined;
  onLift: (drag: Drag) => void;
  onRelease: (drag: Drag) => void;
  onCancel: (drag: Drag) => void;
}) {
  const [drag, setDrag] = useState<Drag | null>(null);
  const [press, setPress] = useState<Press | null>(null);
  const overlayRef = useRef<HTMLDivElement>(null);
  const holdingRef = useRef(false);

  const target = (spot: Spot) =>
    setDrag((current) => (current && !sameSpot(current.target, spot) ? { ...current, target: spot } : current));

  function lift(deal: DealCard, card?: HTMLElement) {
    const from = locate(deal.id);
    if (!from) return false;
    const held: Drag = { deal, from, target: from, overlay: card?.getBoundingClientRect() };
    setDrag(held);
    onLift(held);
    return true;
  }

  function end(finish: (drag: Drag) => void) {
    if (!drag) return;
    setDrag(null);
    finish(drag);
  }

  const liftPressed = useEffectEvent((pressed: Press) => lift(pressed.deal, pressed.card));
  const releasePointer = useEffectEvent(() => end(onRelease));
  const cancelPointer = useEffectEvent(() => end(onCancel));
  const follow = useEffectEvent((pressed: Press, point: Point) => {
    const area = areaRef.current;
    if (!area || !drag) return;
    if (overlayRef.current) {
      overlayRef.current.style.translate = `${point.x - pressed.x}px ${point.y - pressed.y}px`;
    }
    scrollNearEdge(area, drag.target.stageId, point);
    const spot = spotUnder(area, drag.deal.id, point);
    if (spot) target(spot);
  });

  useEffect(() => {
    if (!press) return;
    const controller = new AbortController();
    const { signal } = controller;
    let point: Point = press;
    let frame = 0;
    let cancelled = false;

    const step = () => {
      follow(press, point);
      frame = requestAnimationFrame(step);
    };
    const start = () => {
      holdingRef.current = liftPressed(press);
      if (holdingRef.current) frame = requestAnimationFrame(step);
      else setPress(null);
    };
    const timer = press.touch ? setTimeout(start, longPress) : undefined;

    window.addEventListener(
      "pointermove",
      ({ clientX: x, clientY: y }) => {
        point = { x, y };
        if (holdingRef.current || cancelled || Math.hypot(x - press.x, y - press.y) < moveToStart) return;
        if (press.touch) setPress(null);
        else start();
      },
      { signal },
    );
    window.addEventListener(
      "pointerup",
      () => {
        if (holdingRef.current || cancelled) swallowClick();
        if (holdingRef.current) releasePointer();
        setPress(null);
      },
      { signal },
    );
    const giveUp = () => {
      if (holdingRef.current) cancelPointer();
      setPress(null);
    };
    window.addEventListener("pointercancel", giveUp, { signal });
    window.addEventListener("blur", giveUp, { signal });
    window.addEventListener(
      "keydown",
      (event) => {
        if (!holdingRef.current) return;
        event.preventDefault();
        event.stopPropagation();
        if (event.key !== "Escape") return;
        holdingRef.current = false;
        cancelled = true;
        cancelAnimationFrame(frame);
        cancelPointer();
      },
      { signal, capture: true },
    );
    window.addEventListener("selectstart", (event) => event.preventDefault(), { signal });
    window.addEventListener(
      "contextmenu",
      (event) => {
        if (press.touch) event.preventDefault();
      },
      { signal },
    );
    return () => {
      holdingRef.current = false;
      controller.abort();
      clearTimeout(timer);
      cancelAnimationFrame(frame);
    };
  }, [press]);

  useEffect(() => {
    const view = viewRef.current;
    const holdScroll = (event: TouchEvent) => {
      if (holdingRef.current) event.preventDefault();
    };
    view?.addEventListener("touchmove", holdScroll, { passive: false });
    return () => view?.removeEventListener("touchmove", holdScroll);
  }, [viewRef]);

  return {
    drag,
    overlayRef,
    lift,
    target,
    release: () => end(onRelease),
    cancel: () => end(onCancel),
    onPointerDown(event: React.PointerEvent<HTMLElement>, deal: DealCard) {
      const { button, clientX: x, clientY: y, currentTarget: card, isPrimary, pointerType, target } = event;
      if (button !== 0 || !isPrimary || drag || !window.matchMedia("(min-width: 768px)").matches) return;
      const control = target instanceof Element && target.closest<HTMLElement>("button");
      if (control && control.dataset.control !== "handle") return;
      setPress({ deal, card, x, y, touch: pointerType === "touch" });
    },
  };
}
