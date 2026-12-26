import { useLayoutEffect, useRef } from "react";
import { flushSync } from "react-dom";
import { focusOnMount } from "@/components/shared/failure-text";
import type { Forms } from "./security-page";

// The chat may have been opened over the page while the form was being sent.
export const isUnderDialog = () => Boolean(document.activeElement?.closest("[role=dialog]"));

export function focusOnPage(element: HTMLElement | null | undefined) {
  if (!isUnderDialog()) focusOnMount(element ?? null);
}

// While `reason` is there, no other form opens in the place of this one.
export function useWaitsFor({ setWaitsFor }: Forms, reason: string | false) {
  useLayoutEffect(() => {
    if (!reason) return;
    setWaitsFor(reason);
    return () => setWaitsFor(null);
  }, [reason, setWaitsFor]);
}

export function useFormFocus(forms: Forms) {
  const triggerRef = useRef<HTMLButtonElement>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const close = () => {
    flushSync(() => forms.show(null));
    focusOnPage(triggerRef.current ?? headingRef.current);
  };
  const focusHeading = () => focusOnPage(headingRef.current);
  return { triggerRef, headingRef, close, focusHeading };
}
