import { useSyncExternalStore } from "react";

function subscribe(onChange: () => void) {
  const { visualViewport } = window;
  visualViewport?.addEventListener("resize", onChange);
  visualViewport?.addEventListener("scroll", onChange);
  window.addEventListener("resize", onChange);
  return () => {
    visualViewport?.removeEventListener("resize", onChange);
    visualViewport?.removeEventListener("scroll", onChange);
    window.removeEventListener("resize", onChange);
  };
}

function read() {
  const { innerHeight, visualViewport } = window;
  // Zoomed with the fingers, the person moves the page by hand. And iOS 26 may keep 24px less after the keyboard is gone.
  if (!visualViewport || visualViewport.scale !== 1 || innerHeight - visualViewport.height < 40) return `${innerHeight} ${innerHeight} 0`;
  return [innerHeight, visualViewport.height, visualViewport.offsetTop].map(Math.round).join(" ");
}

// On the iPhone the keyboard covers the page instead of making it smaller.
export function useVisibleArea() {
  const [whole, height, top] = useSyncExternalStore(subscribe, read, () => "800 800 0").split(" ").map(Number);
  return { height, below: Math.max(0, whole - height - top), isLow: height < 600, style: height < whole ? { height, top, bottom: "auto" } : undefined };
}
