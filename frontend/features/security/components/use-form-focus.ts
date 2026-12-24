import { useRef } from "react";
import { flushSync } from "react-dom";
import type { Forms } from "./security-page";

export function useFormFocus(forms: Forms) {
  const triggerRef = useRef<HTMLButtonElement>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const close = () => {
    flushSync(() => forms.show(null));
    // The chat may have been opened over the page while the form was being sent.
    if (document.activeElement?.closest("[role=dialog]")) return;
    (triggerRef.current ?? headingRef.current)?.focus();
  };
  return { triggerRef, headingRef, close };
}
