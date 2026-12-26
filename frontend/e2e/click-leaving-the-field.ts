import { expect, type Locator, type Page } from "@playwright/test";

export async function clickLeavingTheField(page: Page, confirm: Locator) {
  // Not in the half second after the sheet opens.
  await expect(confirm).toBeEnabled();
  await confirm.scrollIntoViewIfNeeded();
  const dialog = page.getByRole("dialog");
  const places = () =>
    dialog.evaluate((sheet) =>
      [...sheet.querySelectorAll("input, button, p:not([role=status])")].map((element) => element.getBoundingClientRect().top),
    );
  const box = await confirm.boundingBox();
  if (!box) throw new Error("the button is not on screen");
  const before = await places();
  await page.mouse.move(box.x + box.width / 2, box.y + 4);
  await page.mouse.down();
  await expect(page.locator("input:focus")).toHaveCount(0);
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  const after = await places();
  await page.mouse.up();
  expect(after).toEqual(before);
}
