import AxeBuilder from "@axe-core/playwright";
import { expect, type Page } from "@playwright/test";

export async function expectAccessible(page: Page, width: number) {
  await expect(page).toHaveTitle(/\S/);
  const dark = await page.evaluate(() => window.matchMedia("(prefers-color-scheme: dark)").matches);
  await expect(page.locator("html")).toHaveClass(dark ? /dark/ : /light/);
  await page.evaluate(() => document.fonts.ready.then(() => {}));
  await page.waitForFunction(() => document.getAnimations().every((animation) => animation.playState !== "running"));
  const results = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
    .analyze();
  expect(results.violations).toEqual([]);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
}
