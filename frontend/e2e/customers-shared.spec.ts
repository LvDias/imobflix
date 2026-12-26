import type { Page } from "@playwright/test";
import { expectAccessible } from "./axe";
import { expect, test } from "./test";

const members = [
  { id: "membro-ana", name: "Ana Exemplo", is_current_user: true },
  { id: "membro-caio", name: "Caio Teste", is_current_user: false },
].map((member) => ({ ...member, email: null, role: "broker", finance_granted: false }));

async function openGallery(page: Page, width: number, colorScheme: "light" | "dark" = "light") {
  await page.route("**/api/members?*", (route) =>
    route.fulfill({ json: { data: members, meta: { page: 1, per_page: 100, total: members.length } } }),
  );
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto("/componentes/clientes");
  await expect(page.getByRole("checkbox", { name: "Ana Exemplo (você)" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Mostrar CPF" })).toBeVisible();
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`customer pieces have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await openGallery(page, width, colorScheme);
      await page.getByRole("searchbox", { name: "Buscar cliente" }).fill("ex");
      await expect(page.getByText("1 cliente encontrado.")).toBeVisible();
      await page.getByRole("button", { name: "Simular repetido" }).click();
      await expect(page.getByRole("heading", { name: "Esta pessoa já está cadastrada?" })).toBeFocused();
      await page.getByRole("button", { name: "Escolher arquivo" }).click();
      await page.getByLabel("CEP").fill("7400");
      await page.getByRole("button", { name: "Conferir dados" }).click();
      await expect(page.getByText("CEP inválido. Informe os 8 números.")).toBeVisible();
      await page.getByLabel("Tipo do documento").selectOption("CPF");
      await page
        .locator("input[type=file]")
        .setInputFiles({ name: "documento.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF") });
      await expect(page.getByText("Enviando… 40%")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`customer sheets have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await openGallery(page, width, colorScheme);
      await page.getByRole("button", { name: "Novo follow-up" }).click();
      const followUp = page.getByRole("dialog", { name: "Novo follow-up" });
      await expect(followUp.getByRole("radio", { name: "Ana Exemplo (você)" })).toBeChecked();
      await followUp.getByRole("button", { name: "Salvar" }).press("Enter");
      await expect(followUp.getByText("Escolha um cliente.")).toBeVisible();
      await expectAccessible(page, width);
      await page.keyboard.press("Escape");

      await page.getByRole("button", { name: "Concluir: Ligar para confirmar a visita" }).click();
      const completion = page.getByRole("dialog", { name: "Concluir follow-up" });
      await completion.getByLabel("Como foi? (opcional)").fill("Confirmada");
      await expect(completion.getByRole("radio", { name: "Anotação" })).toBeChecked();
      await expectAccessible(page, width);
      await completion.getByLabel("Como foi? (opcional)").fill("");
      await page.keyboard.press("Escape");
      await expect(completion).toBeHidden();

      await page.getByRole("button", { name: "Registrar contato" }).click();
      const activity = page.getByRole("dialog", { name: "Registrar contato" });
      await activity.getByRole("radio", { name: "Proposta" }).click();
      await expect(activity.getByLabel("Valor da proposta em reais (opcional)")).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

test("a follow-up is completed and the next one created by keyboard at 360px", async ({ page }) => {
  await openGallery(page, 360);
  await page.getByRole("button", { name: "Concluir: Ligar para confirmar a visita" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "Concluir follow-up" })).toBeVisible();
  await page.getByRole("checkbox", { name: "Criar o próximo follow-up" }).focus();
  await page.keyboard.press("Space");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  const next = page.getByRole("dialog", { name: "Novo follow-up" });
  await expect(next.getByLabel("O que fazer?")).toBeFocused();
  await expect(next.getByLabel("O que fazer?")).toHaveValue("Ligar para confirmar a visita");
  await page.keyboard.type("Enviar proposta");
  await expect(next.getByLabel("O que fazer?")).toHaveValue("Enviar proposta");
  await next.getByRole("button", { name: "Amanhã" }).press("Enter");
  await next.getByRole("button", { name: "Salvar" }).press("Enter");
  await expect(next).toBeHidden();
  await expect(page.getByRole("listitem").filter({ hasText: "Enviar a planta" })).toBeFocused();
});

test("the last removal goes back to the heading, and more entries take the focus", async ({ page }) => {
  await openGallery(page, 1280);
  for (const action of ["Ligar para confirmar a visita", "Enviar a planta"]) {
    await page.getByRole("button", { name: `Editar: ${action}` }).click();
    await page.getByRole("button", { name: "Remover follow-up" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Remover" }).click();
    await expect(page.getByRole("alertdialog")).toBeHidden();
    await expect(page.getByRole("dialog")).toBeHidden();
  }
  await expect(page.getByRole("heading", { name: "Follow-ups" })).toBeFocused();
  await page.getByRole("button", { name: "Carregar mais" }).click();
  await expect(page.getByRole("listitem").filter({ hasText: "Ligação" })).toBeFocused();
});

test("a half-typed time is refused, not taken as no time", async ({ page }) => {
  await openGallery(page, 1280);
  await page.getByRole("button", { name: "Novo follow-up" }).click();
  const sheet = page.getByRole("dialog", { name: "Novo follow-up" });
  await sheet.getByLabel("Horário (opcional)").focus();
  await page.keyboard.type("14");
  await sheet.getByRole("button", { name: "Salvar" }).click();
  await expect(sheet.getByText("Informe um horário válido.")).toBeVisible();
});
