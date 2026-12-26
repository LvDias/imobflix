import { fireEvent } from "@testing-library/react";
import { onTestFinished } from "vitest";

// Most of a record starts in closed rows: opens them all as soon as they are on the page.
export function openRowsWhenShown() {
  const observer = new MutationObserver(() => {
    const button = [...document.querySelectorAll("button")].find((one) => one.textContent === "Abrir tudo");
    if (!button) return;
    observer.disconnect();
    fireEvent.click(button);
  });
  observer.observe(document.body, { childList: true, subtree: true });
  onTestFinished(() => observer.disconnect());
}
