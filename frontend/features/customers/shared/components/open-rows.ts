import { fireEvent } from "@testing-library/react";
import { onTestFinished } from "vitest";

// Most of a record starts in closed rows: opens them all as soon as they are on the page.
export function openRowsWhenShown(...more: string[]) {
  const wanted = new Set(["Abrir tudo", ...more]);
  const observer = new MutationObserver(() => {
    for (const button of document.querySelectorAll("button")) {
      // Once each: the same button then says the opposite.
      if (!wanted.delete(button.textContent ?? "")) continue;
      fireEvent.click(button);
    }
    if (wanted.size === 0) observer.disconnect();
  });
  observer.observe(document.body, { childList: true, subtree: true });
  onTestFinished(() => observer.disconnect());
}
