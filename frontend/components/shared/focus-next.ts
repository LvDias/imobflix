import { useEffect, useLayoutEffect, useRef, useState } from "react";

// Nobody went somewhere else: the focus is in the place, or in what is around it. A sheet takes it when the element inside
// that had it is gone.
export function isFocusAround(place: Element | null) {
  return document.activeElement?.contains(place) ?? false;
}

export function focusNext(row: HTMLElement, target: HTMLElement | null) {
  const { activeElement } = document;
  if (activeElement === document.body || row.contains(activeElement)) target?.focus();
}

export function rowAfter(row: HTMLElement) {
  const next = row.nextElementSibling;
  return next instanceof HTMLElement ? next : null;
}

export function useAfterRedraw() {
  const waiting = useRef<() => void>(undefined);
  const [turn, setTurn] = useState(0);
  useEffect(() => {
    const move = waiting.current;
    waiting.current = undefined;
    move?.();
  }, [turn]);
  return (move: () => void) => {
    waiting.current = move;
    setTurn((last) => last + 1);
  };
}

export function useRemovalLanding() {
  const landingRef = useRef<HTMLElement>(null);
  useEffect(
    () => () => {
      if (document.activeElement === document.body) landingRef.current?.focus();
    },
    [],
  );
  return landingRef;
}

function landAfter(row: HTMLElement, next: HTMLElement | null, headingRef: React.RefObject<HTMLElement | null>) {
  const target = next?.isConnected ? next : headingRef.current;
  if (!row.isConnected && isFocusAround(target)) target?.focus();
}

// When a row leaves with the focus inside, for example because someone else removed it, goes to the next row or to the heading.
export function useLandingAfterRow(
  rowRef: React.RefObject<HTMLElement | null>,
  headingRef: React.RefObject<HTMLElement | null>,
) {
  useLayoutEffect(() => {
    const row = rowRef.current;
    return () => {
      if (!row?.contains(document.activeElement)) return;
      setTimeout(landAfter, 0, row, rowAfter(row), headingRef);
    };
  }, [headingRef, rowRef]);
}
