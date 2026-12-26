import { expect, type Locator } from "@playwright/test";

export async function centerOf(button: Locator) {
  const { x, y, width, height } = (await button.boundingBox())!;
  return { x: x + width / 2, y: y + height / 2 };
}

/**
 * Scrolls the page until the button is at this height and stays there, with room around the page for that. A page that has
 * just closed a question or a sheet may not take the first scroll, so it scrolls again.
 */
export async function putAtHeight(button: Locator, y: number) {
  await expect(button.page().locator("[data-scroll-locked]")).toHaveCount(0);
  await expect
    .poll(
      () =>
        button.evaluate(async (element, y) => {
          element.closest("main")!.style.paddingBlock = "100vh";
          const distance = () => {
            const { top, height } = element.getBoundingClientRect();
            return top + height / 2 - y;
          };
          window.scrollBy(0, distance());
          for (let frame = 0; frame < 3; frame++) await new Promise(requestAnimationFrame);
          return Math.abs(distance());
        }, y),
      { message: "the button is at the height of the second press" },
    )
    .toBeLessThan(2);
}
