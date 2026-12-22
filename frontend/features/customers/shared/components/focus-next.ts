import { useEffect, useRef } from "react";

export function focusNext(row: HTMLElement, target: HTMLElement | null) {
  const { activeElement } = document;
  if (activeElement === document.body || row.contains(activeElement)) target?.focus();
}

export function rowAfter(row: HTMLElement) {
  const next = row.nextElementSibling;
  return next instanceof HTMLElement ? next : null;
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
