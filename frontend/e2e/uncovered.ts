import type { Locator } from "@playwright/test";

// Not behind the menu at the bottom of a phone, which toBeInViewport does not see.
export const isUncovered = (locator: Locator) =>
  locator.evaluate((element) => {
    const { left, top, height } = element.getBoundingClientRect();
    return [1, height - 1].every((y) => element.contains(document.elementFromPoint(left + 5, top + y)));
  });
