import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { isShown } from "./shown-element";

// Nobody went somewhere else: the focus is in the place, or in what is around it. A click in Safari leaves the focus there,
// and so does an element that is gone. One in a page left behind, which Next keeps hidden, is as good as gone. After a sheet closes, or after code gave the focus, `body` alone tells that it is lost.
export function isFocusAround(place: Element | null) {
  const active = document.activeElement;
  if (active instanceof HTMLElement && !isShown(active)) return place !== null;
  return active?.contains(place) ?? false;
}

// Only from where the person was: in the row, or in what is around it or the target. The row is needed
// when something between it and the target may take the focus of a click, such as a block of the finance.
export function focusNext(row: HTMLElement | null, target: HTMLElement | null) {
  if (row?.contains(document.activeElement) || isFocusAround(row) || isFocusAround(target)) target?.focus();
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
      focusNext(null, landingRef.current);
    },
    [],
  );
  return landingRef;
}

function landAfter(row: HTMLElement, next: HTMLElement | null, headingRef: React.RefObject<HTMLElement | null>) {
  if (!row.isConnected) focusNext(null, next?.isConnected ? next : headingRef.current);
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

// The button and the notice of a failure take the place of each other: who had the focus in the one that leaves
// goes to the one that arrives in the same drawing. `moveOn` takes the focus from there, unless the person went elsewhere.
export function useKeptFocus() {
  const hadFocus = useRef(false);
  const shown = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    hadFocus.current = false;
    return () => {
      hadFocus.current = false;
    };
  });
  const buttonRef = useCallback((button: HTMLButtonElement | null) => {
    if (!button) return;
    shown.current = button;
    if (hadFocus.current) button.focus();
    return () => {
      shown.current = null;
      hadFocus.current = document.activeElement === button;
    };
  }, []);
  const moveOn = useCallback((target: HTMLElement) => focusNext(shown.current, target), []);
  return { buttonRef, shown, moveOn };
}
