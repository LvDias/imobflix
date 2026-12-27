"use client";

import { useEffect, useRef, useState } from "react";
import { cn } from "cn";

// Out of sight while the form is on the screen, but keeping its place: coming back, it would push what has the focus off the
// screen. Not there with text at 200%, when it would take half of the screen.
export function PhoneBar({ formId, children }: { formId: string; children: React.ReactNode }) {
  const [isFormShown, setIsFormShown] = useState(false);
  const bar = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // The preview draws it in a frame, which is another document.
    const form = bar.current?.ownerDocument.getElementById(formId);
    if (!form) return;
    const observer = new IntersectionObserver(([entry]) => setIsFormShown(entry.isIntersecting));
    observer.observe(form);
    return () => observer.disconnect();
  }, [formId]);
  return (
    <div
      ref={bar}
      className={cn(
        "sticky bottom-0 z-10 flex flex-wrap items-center justify-between gap-x-4 gap-y-2 border-t bg-background px-4 pt-2.5 pb-[calc(0.625rem+env(safe-area-inset-bottom))] lg:hidden large-text:hidden",
        isFormShown && "invisible",
      )}
    >
      {children}
    </div>
  );
}
