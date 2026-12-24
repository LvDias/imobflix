import { useRef } from "react";
import { flushSync } from "react-dom";
import type { Forms } from "./security-page";

// The chat may have been opened over the page while the form was being sent.
function focusOnPage(element: HTMLElement | null) {
  if (!document.activeElement?.closest("[role=dialog]")) element?.focus();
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
