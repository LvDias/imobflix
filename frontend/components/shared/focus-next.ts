import { useEffect, useRef, useState } from "react";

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
