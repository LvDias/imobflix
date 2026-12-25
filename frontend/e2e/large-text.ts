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
  await settled(page);
  expect(await page.evaluate(() => getComputedStyle(document.documentElement).fontSize)).toBe("32px");
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
  await expect.poll(() => page.evaluate(findLost, width)).toEqual([]);
  if (save) await expectInReach(save);
}

// The two columns of a record, on a computer: neither squeezes what is in it.
export async function expectColumnsFit(page: Page) {
  await settled(page);
  const [columns, squeezed] = await page.evaluate(() => {
    const grid = [...document.querySelectorAll("main .grid")].find((each) => each.checkVisibility() && getComputedStyle(each).gridTemplateColumns.endsWith(" 400px"));
    const boxes = grid ? [...grid.querySelectorAll("section, dl, ol, ul, [data-slot=table-container]")] : [];
    const wide = boxes.filter((box) => box.checkVisibility() && box.clientWidth > 1 && box.scrollWidth > box.clientWidth + 2);
    return [Boolean(grid), wide.map((box) => (box.textContent ?? "").trim().slice(0, 50))] as const;
  });
  expect(columns).toBe(true);
  expect(squeezed).toEqual([]);
}

export async function settled(page: Page) {
  await page.evaluate(() => document.fonts.ready.then(() => {}));
  await page.waitForFunction(() => document.getAnimations().every((animation) => animation.playState !== "running"));
}

// Whole on the screen after scrolling, and with nothing over it.
export async function expectInReach(control: Locator) {
  await control.scrollIntoViewIfNeeded();
  await expect(control).toBeInViewport({ ratio: 0.99 });
  await control.click({ trial: true });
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

  // Columns side by side, as in the board: they scroll inside their own region, and each one has to fit in it.
  const isRow = (element: Element) => getComputedStyle(element).scrollSnapType.startsWith("x");
  const columnOf = (element: Element) => ancestors(element).find((each) => each.parentElement && isRow(each.parentElement));

  for (const box of [root, ...root.querySelectorAll("*")]) {
    const { overflowY } = getComputedStyle(box);
    if (!["auto", "scroll"].includes(overflowY) || !isShown(box) || box.closest("nav, textarea")) continue;
    if (isRow(box)) {
      for (const column of box.children) {
        if (column.getBoundingClientRect().width > box.clientWidth + slack) lost.push(`wider than its region: ${nameOf(column)}`);
      }
      continue;
    }
    if (box.scrollWidth > box.clientWidth + slack) lost.push(`scrolls to the side: ${nameOf(box)}`);
  }

  const controlSelector = "button, a[href], input, select, textarea, [role=radio], [role=checkbox]";
  const texts = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  while (texts.nextNode()) {
    const text = texts.currentNode;
    const parent = text.parentElement;
    // The browser itself cuts the chosen option of a list, which opens whole. A badge has no other place that shows its name.
    if (!text.textContent?.trim() || !parent || parent.closest("select, textarea, script, style, .truncate:not([data-slot=badge] *), datalist") || !isShown(parent)) continue;
    const ellipsis = parent.closest("[data-slot=badge] .truncate");
    if (ellipsis && ellipsis.scrollWidth > ellipsis.clientWidth) lost.push(`cut: ${nameOf(ellipsis)}`);
    const range = document.createRange();
    range.selectNodeContents(text);
    const shown = range.getBoundingClientRect();
    const chain = ancestors(parent);
    const scrollsAside = chain.some((each) => each.matches("nav") && getComputedStyle(each).overflowX === "auto");
    const { left: start, right: end } = columnOf(parent)?.getBoundingClientRect() ?? { left: 0, right: width };
    if (!scrollsAside && (shown.left < start - slack || shown.right > end + slack)) lost.push(`out of the screen: ${nameOf(parent)}`);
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
  // What is scrolled out of its region is cut there, and is not over what stays around the region, as the button that closes a sheet.
  const scrollerOf = (element: Element) =>
    ancestors(element).slice(1).find((each) => root.contains(each) && ["auto", "scroll"].includes(getComputedStyle(each).overflowY));
  const controls = [...root.querySelectorAll(controlSelector)]
    .filter((control) => isShown(control) && !control.closest("[aria-hidden=true]"))
    .map((control) => ({ control, layer: layerOf(control), scroller: scrollerOf(control), box: control.getBoundingClientRect() }))
    .filter(({ box }) => box.width > 1 && box.height > 1);
  // A button inside a field, as the one that shows the password, covers only the padding kept for it, and never what is typed.
  const covered = (one: (typeof controls)[number], other: DOMRect) => {
    const { left, right, top, bottom } = one.box;
    const isInside = other.left >= left - slack && other.right <= right + slack && other.top >= top - slack && other.bottom <= bottom + slack;
    if (!one.control.matches("input") || !isInside) return one.box;
    const { paddingLeft, paddingRight } = getComputedStyle(one.control);
    return { left: left + parseFloat(paddingLeft), right: right - parseFloat(paddingRight), top, bottom };
  };
  controls.forEach((one, index) => {
    for (const other of controls.slice(index + 1)) {
      if (one.layer !== other.layer || one.control.contains(other.control)) continue;
      const [first, second] = [covered(one, other.box), covered(other, one.box)];
      const across = Math.min(first.right, second.right) - Math.max(first.left, second.left);
      const regions = one.scroller === other.scroller ? [] : [one.scroller, other.scroller].flatMap((each) => each?.getBoundingClientRect() ?? []);
      const down =
        Math.min(first.bottom, second.bottom, ...regions.map(({ bottom }) => bottom)) -
        Math.max(first.top, second.top, ...regions.map(({ top }) => top));
      if (across > slack && down > slack) lost.push(`one over the other: ${nameOf(one.control)} and ${nameOf(other.control)}`);
    }
  });
  return [...new Set(lost)];
}
