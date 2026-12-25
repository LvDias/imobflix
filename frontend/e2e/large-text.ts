import type { Locator, Page } from "@playwright/test";
import { expect, test } from "./test";

const width = 320;

// The narrowest phone, with the text size of the browser at 200%. Before the first `goto`.
export async function largeText(page: Page) {
  test.skip(page.context().browser()?.browserType().name() !== "chromium", "Only Chromium lets a test change the text size of the browser.");
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  const session = await page.context().newCDPSession(page);
  await session.send("Page.setFontSizes", { fontSizes: { standard: 32, fixed: 26 } });
}

// Of the open sheet or question, or of the whole page. `save` is the button that sends the form.
export async function expectNothingLost(page: Page, save?: Locator) {
  await page.evaluate(() => document.fonts.ready.then(() => {}));
  await page.waitForFunction(() => document.getAnimations().every((animation) => animation.playState !== "running"));
  expect(await page.evaluate(() => getComputedStyle(document.documentElement).fontSize)).toBe("32px");
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
  await expect.poll(() => page.evaluate(findLost, width)).toEqual([]);
  if (!save) return;
  await save.scrollIntoViewIfNeeded();
  await expect(save).toBeInViewport({ ratio: 0.99 });
  await save.click({ trial: true });
}

// Runs in the page: it can use nothing from outside.
function findLost(width: number) {
  const slack = 2;
  const lost: string[] = [];
  const dialogs = [...document.querySelectorAll("[role=dialog], [role=alertdialog]")].filter((dialog) => dialog.checkVisibility());
  const root = dialogs.at(-1) ?? document.body;
  const nameOf = (element: Element) =>
    `${element.tagName.toLowerCase()} "${(element.getAttribute("aria-label") ?? element.textContent ?? "").trim().slice(0, 50)}"`;
  const ancestors = (element: Element) => {
    const all: Element[] = [];
    for (let next: Element | null = element; next; next = next.parentElement) all.push(next);
    return all;
  };
  const isShown = (element: Element) =>
    element.checkVisibility({ opacityProperty: true, visibilityProperty: true }) &&
    // What only screen readers get is one pixel wide, or cut whole when it has a padding: a link that shows with the focus.
    !ancestors(element).some((each) => {
      const { position, clipPath } = getComputedStyle(each);
      return position === "absolute" && ((each as HTMLElement).offsetWidth <= 1 || clipPath === "inset(50%)");
    });

  for (const box of [root, ...root.querySelectorAll("*")]) {
    const { overflowY } = getComputedStyle(box);
    if (!["auto", "scroll"].includes(overflowY) || !isShown(box) || box.closest("nav, textarea")) continue;
    if (box.scrollWidth > box.clientWidth + slack) lost.push(`scrolls to the side: ${nameOf(box)}`);
  }

  const controlSelector = "button, a[href], input, select, textarea, [role=radio], [role=checkbox]";
  const texts = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  while (texts.nextNode()) {
    const text = texts.currentNode;
    const parent = text.parentElement;
    // The browser itself cuts the chosen option of a list, which opens whole.
    if (!text.textContent?.trim() || !parent || parent.closest("select, textarea, script, style, .truncate, datalist") || !isShown(parent)) continue;
    const range = document.createRange();
    range.selectNodeContents(text);
    const shown = range.getBoundingClientRect();
    const chain = ancestors(parent);
    const scrollsAside = chain.some((each) => each.matches("nav") && getComputedStyle(each).overflowX === "auto");
    if (!scrollsAside && (shown.left < -slack || shown.right > width + slack)) lost.push(`out of the screen: ${nameOf(parent)}`);
    // Nothing leaves its own button, not even over the space beside it.
    const own = parent.closest("button, a[href], [data-slot=badge]");
    const cutting = chain.filter((each) => {
      const { overflowX, overflowY } = getComputedStyle(each);
      return [overflowX, overflowY].some((value) => value === "hidden" || value === "clip") && each !== document.body && each !== document.documentElement;
    });
    for (const box of new Set([...cutting, ...(own ? [own] : [])])) {
      const { left, right, top, bottom } = box.getBoundingClientRect();
      const isCut = shown.left < left - slack || shown.right > right + slack || shown.top < top - slack || shown.bottom > bottom + slack;
      // The rectangles of an inline link are its lines: the text is always inside.
      if (isCut && getComputedStyle(box).display !== "inline") lost.push(`cut: ${nameOf(parent)}`);
    }
  }

  // What stays in place over the page covers it on purpose, and scrolling uncovers it.
  const layerOf = (element: Element) =>
    ancestors(element).find((each) => ["fixed", "sticky"].includes(getComputedStyle(each).position)) ?? root;
  const controls = [...root.querySelectorAll(controlSelector)]
    .filter((control) => isShown(control) && !control.closest("[aria-hidden=true]"))
    .map((control) => ({ control, layer: layerOf(control), box: control.getBoundingClientRect() }))
    .filter(({ box }) => box.width > 1 && box.height > 1);
  controls.forEach((one, index) => {
    for (const other of controls.slice(index + 1)) {
      if (one.layer !== other.layer || one.control.contains(other.control)) continue;
      const across = Math.min(one.box.right, other.box.right) - Math.max(one.box.left, other.box.left);
      const down = Math.min(one.box.bottom, other.box.bottom) - Math.max(one.box.top, other.box.top);
      if (across > slack && down > slack) lost.push(`one over the other: ${nameOf(one.control)} and ${nameOf(other.control)}`);
    }
  });
  return [...new Set(lost)];
}
