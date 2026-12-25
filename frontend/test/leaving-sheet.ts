import { act } from "@testing-library/react";
import { onTestFinished } from "vitest";

// jsdom runs no animation, and a sheet or a question leaves at once. This keeps it on the screen, as in a browser, until `gone`.
export function holdLeavingSheets() {
  const style = document.head.appendChild(document.createElement("style"));
  style.textContent = ':is([role=dialog], [role=alertdialog])[data-state="closed"] { animation-name: leave; }';
  onTestFinished(() => style.remove());
  return {
    gone: (sheet: Element) => act(async () => void sheet.dispatchEvent(Object.assign(new Event("animationend"), { animationName: "leave" }))),
  };
}
