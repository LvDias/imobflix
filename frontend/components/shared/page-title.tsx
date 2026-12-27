"use client";

import { useEffect, useRef } from "react";

let initialLoadDone = false;

// For a page without this title: the next one takes the focus, as after any other page.
export const leaveFirstPage = () => {
  initialLoadDone = true;
};

export function PageTitle({ children }: { children: React.ReactNode }) {
  const ref = useRef<HTMLHeadingElement>(null);

  useEffect(() => {
    if (initialLoadDone) {
      ref.current?.focus();
      return;
    }
    const id = setTimeout(() => {
      initialLoadDone = true;
    });
    return () => clearTimeout(id);
  }, []);

  return (
    <h1 ref={ref} tabIndex={-1} className="text-xl font-semibold wrap-anywhere md:text-2xl">
      {children}
    </h1>
  );
}
