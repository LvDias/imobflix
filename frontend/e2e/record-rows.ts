import { expect, type Page } from "@playwright/test";

// The blocks of a property start as closed rows. A page that the person comes back to may have them open already.
export async function openAll(page: Page) {
  const button = page.getByRole("button", { name: /^(Abrir|Fechar) tudo$/ });
  if ((await button.textContent()) === "Abrir tudo") await button.click();
  await expect(button).toHaveText("Fechar tudo");
}
