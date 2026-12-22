import { useRef } from "react";
import { flushSync } from "react-dom";
import type { Forms } from "./security-page";

export function useFormFocus(forms: Forms) {
  const triggerRef = useRef<HTMLButtonElement>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const close = () => {
    flushSync(() => forms.show(null));
    (triggerRef.current ?? headingRef.current)?.focus();
  };
  return { triggerRef, headingRef, close };
}
