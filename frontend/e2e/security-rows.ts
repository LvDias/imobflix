import { expect, type Locator, type Page } from "@playwright/test";

const rows = ["E-mail e celular", "Senha", "Verificação em duas etapas", "Aparelhos conectados", "Baixar meus dados"] as const;
export type SecurityRow = (typeof rows)[number];

// The button of the row comes before the ones inside it.
export const rowButton = (page: Page, title: SecurityRow) =>
  page.getByRole("region", { name: title, exact: true }).getByRole("button").first();

// The rows of Segurança start closed.
export async function openSecurityRow(page: Page, title: SecurityRow) {
  const toggle = rowButton(page, title);
  if ((await toggle.getAttribute("aria-expanded")) === "false") await toggle.click();
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
}

export async function openSecurityRows(page: Page) {
  for (const title of rows) await openSecurityRow(page, title);
}

// Every touch on the rows: the line and its title by the mouse, and its button by the keyboard. `stays` has to be there after
// each one: the next would open again what the last had closed.
export async function touchEveryRow(page: Page, stays: Locator) {
  for (const title of rows) {
    const toggle = rowButton(page, title);
    for (const touch of [
      () => toggle.click({ force: true }),
      () => page.getByRole("heading", { name: title, exact: true }).click({ force: true }),
      () => toggle.press("Enter"),
      () => toggle.press("Space"),
    ]) {
      await touch();
      await expect(stays).toBeVisible();
    }
  }
}
