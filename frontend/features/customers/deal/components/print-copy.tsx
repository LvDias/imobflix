"use client";

import { useLayoutEffect, useRef } from "react";
import { createPortal } from "react-dom";

// The only thing that goes to paper while it is there: app/globals.css hides the rest of the page.
export function PrintCopy({ children }: { children: React.ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  // Next keeps a page left behind, with its sheet: there the effect is undone, and another page prints as itself.
  useLayoutEffect(() => {
    const copy = ref.current;
    copy?.setAttribute("data-print", "");
    return () => copy?.removeAttribute("data-print");
  }, []);
  return createPortal(
    <div ref={ref} className="hidden">
      {/* The page that stays after a change of account is made of what is in here, and must not keep this. */}
      <div data-not-copied>{children}</div>
    </div>,
    document.body,
  );
}
