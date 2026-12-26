import type { Locator } from "@playwright/test";

export async function centerOf(button: Locator) {
  const { x, y, width, height } = (await button.boundingBox())!;
  return { x: x + width / 2, y: y + height / 2 };
}

/** Scrolls the page until the button is at this height, with room around the page for that. */
export async function putAtHeight(button: Locator, y: number) {
  await button.evaluate((element, y) => {
    element.closest("main")!.style.paddingBlock = "100vh";
    const { top, height } = element.getBoundingClientRect();
    window.scrollBy(0, top + height / 2 - y);
  }, y);
}
