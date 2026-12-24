import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

// Only from where the person was: in the row, or in what is around the target. A click in Safari leaves the focus there,
// and so does an element that is gone.
export function focusNext(row: HTMLElement | null, target: HTMLElement | null) {
  const { activeElement } = document;
  if (row?.contains(activeElement) || activeElement?.contains(target)) target?.focus();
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
  if (row.isConnected || document.activeElement !== document.body) return;
  (next?.isConnected ? next : headingRef.current)?.focus();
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
  return { buttonRef, moveOn };
}
