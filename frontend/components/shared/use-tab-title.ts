import { useEffect } from "react";
import { brandName } from "@/lib/brand";

// For a page that only knows what it is after the API answers: its metadata has a title that tells nothing.
export function useTabTitle(title: string) {
  useEffect(() => {
    const tab = document.querySelector("title");
    if (!tab) return;
    const before = tab.textContent;
    tab.textContent = `${title} · ${brandName}`;
    return () => {
      tab.textContent = before;
    };
  }, [title]);
}
