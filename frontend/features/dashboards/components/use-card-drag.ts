import { useEffect, useEffectEvent, useState } from "react";

const edge = 72;
const scrollStep = 12;

// With a finger or the mouse, from the handle of a card. The card takes the place of the one where it is dropped: the
// others only move then, so that nothing jumps under the pointer.
export function useCardDrag(onDrop: (id: string, over: string) => void) {
  const [drag, setDrag] = useState<{ id: string; over: string } | null>(null);
  const id = drag?.id;
  const drop = useEffectEvent(onDrop);
  useEffect(() => {
    if (!id) return;
    const controller = new AbortController();
    const { signal } = controller;
    let point: { x: number; y: number } | undefined;
    let over = id;
    const follow = () => {
      if (point) {
        if (point.y < edge) window.scrollBy(0, -scrollStep);
        if (point.y > window.innerHeight - edge) window.scrollBy(0, scrollStep);
        const card = document.elementFromPoint(point.x, point.y)?.closest<HTMLElement>("[data-card]");
        const next = card?.dataset.card;
        if (next && next !== over) {
          over = next;
          setDrag({ id, over });
        }
      }
      frame = requestAnimationFrame(follow);
    };
    let frame = requestAnimationFrame(follow);
    const cancel = () => setDrag(null);
    window.addEventListener("pointermove", ({ clientX: x, clientY: y }) => (point = { x, y }), { signal });
    window.addEventListener(
      "pointerup",
      () => {
        setDrag(null);
        if (over !== id) drop(id, over);
      },
      { signal },
    );
    window.addEventListener("pointercancel", cancel, { signal });
    window.addEventListener("blur", cancel, { signal });
    window.addEventListener("keydown", ({ key }) => key === "Escape" && cancel(), { signal });
    window.addEventListener("selectstart", (event) => event.preventDefault(), { signal });
    return () => {
      controller.abort();
      cancelAnimationFrame(frame);
    };
  }, [id]);
  return {
    drag,
    onPointerDown: (event: React.PointerEvent, card: string) => {
      if (event.button === 0 && event.isPrimary) setDrag({ id: card, over: card });
    },
  };
}
