import type { Page } from "@playwright/test";
import { expect } from "./test";

export type Typed = { start: string; press: (string | RegExp)[]; field: string | RegExp; text: string };

export const go = (page: Page, to: string) =>
  page.evaluate(
    (to) => (window as unknown as { next: { router: { push: (to: string) => void } } }).next.router.push(to),
    to,
  );

export async function type(page: Page, { press, field, text }: Omit<Typed, "start">) {
  for (const name of press) {
    await page.getByRole("button", { name, exact: typeof name === "string" }).filter({ visible: true }).first().click();
  }
  const sheet = page.getByRole("dialog").filter({ visible: true });
  const box = sheet.getByLabel(field, { exact: typeof field === "string" }).first();
  await box.fill(text);
  await expect(box).toHaveValue(text);
  return box;
}

// Next keeps the page left behind, hidden, with what was typed. The cache used to forget what the page had read after five
// minutes, and the form went away with it. Call `page.clock.install()` before opening the page.
export async function staysTyped(page: Page, typed: Typed) {
  const box = await type(page, typed);
  const address = page.url();
  await go(page, "/configuracoes/perfil");
  await expect(page).toHaveURL(/perfil$/);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.clock.runFor(6 * 60_000);
  await page.goBack();
  await expect(page).toHaveURL(address);
  await expect(box).toHaveValue(typed.text);
  await page.clock.runFor(1_000);
  await expect(box).toHaveValue(typed.text);
}
