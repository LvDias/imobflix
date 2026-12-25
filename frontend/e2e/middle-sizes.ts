import type { Locator, Page } from "@playwright/test";
import { expectInReach, settled } from "./large-text";
import { expect } from "./test";

// Between the phone and the desktop: a tablet, the same one on its side or a small laptop, and a phone on its side.
export const middleSizes = [
  { width: 768, height: 1024 },
  { width: 1024, height: 768 },
  { width: 844, height: 390 },
];

// The page does not scroll to the side, and its menu, or the button that sends the open sheet, can be used.
export async function expectInPlace(page: Page, save?: Locator) {
  await settled(page);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(page.viewportSize()!.width);
  await expectInReach(save ?? menuOf(page).getByRole("link", { name: "Início" }));
}

const menuOf = (page: Page) => page.getByRole("navigation", { name: "Principal" });

// With the height that the bars of the browser leave to a phone on its side. It changes the size: the last thing of a test.
export async function expectWholeMenu(page: Page) {
  const { width } = page.viewportSize()!;
  await page.setViewportSize({ width, height: 300 });
  const settings = { name: "Configurações" };
  if (width >= 1024) return expectInReach(menuOf(page).getByRole("link", settings));
  await menuOf(page).getByRole("button", { name: /^Mais/ }).click();
  const more = page.getByRole("dialog", { name: "Mais opções" });
  await expect(more).toBeVisible();
  await settled(page);
  await expectInReach(more.getByRole("button", { name: "Fechar" }));
  await expectInReach(more.getByRole("link", settings));
}
