import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];

const account = { id: "conta", name: "Banco com um nome bastante comprido para caber numa tela" };
const longText = "PIX RECEBIDO DE PESSOA EXEMPLO COM UM NOME BASTANTE COMPRIDO 00000000000000000000000000000000000000";
const entry: Schemas["ImportedEntryDto"] = {
  id: "e1",
  date: "2026-12-10",
  description: longText,
  amount: 99_999_999_999,
  brings_money_in: true,
  goes_back_to: null,
  blocked_by: null,
};
const before = { date: "2026-11-10", amount: 99_999_999_999, account: account.name };
const imports: Schemas["ConfirmedImportDto"][] = [
  { id: "nova", account, confirmed_at: "2026-12-22T17:32:00Z", entries: 1, settled_entries: 1, undone_at: null },
  { id: "mudou", account, confirmed_at: "2026-12-21T17:32:00Z", entries: 1, settled_entries: 0, undone_at: null },
  { id: "velha", account, confirmed_at: "2026-12-01T12:00:00Z", entries: 1, settled_entries: 0, undone_at: "2026-12-02T12:00:00Z" },
];
const items: Record<string, Schemas["ImportedEntryDto"][]> = {
  nova: [entry, { ...entry, id: "e2", goes_back_to: before }],
  mudou: [{ ...entry, blocked_by: "commission_changed" }],
};

async function open(page: Page, width: number, colorScheme: "light" | "dark") {
  await page.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, undo_import_enabled: true } } }));
  await page.route("**/api/finance/books/empresa/**", (route) => {
    const { pathname } = new URL(route.request().url());
    const id = pathname.split("/").at(-1) ?? "";
    if (id === "catalog") {
      const accounts = [{ ...account, version: 1 }];
      return route.fulfill({ json: { data: { accounts, cards: [], categories: [], subcategories: [], ids_with_entries: [] } } });
    }
    if (id === "confirmed-imports") return route.fulfill({ json: { data: imports, meta: { page: 1, per_page: 20, total: 3 } } });
    if (items[id]) {
      return route.fulfill({ json: { data: { ...imports.find((one) => one.id === id), items: items[id] } } });
    }
    return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } });
  });
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto("/financeiro/importar?livro=empresa");
  await expect(page.getByRole("heading", { name: "Importações feitas" })).toBeVisible();
  await expect(page.getByText(/^Desfeita em/)).toBeVisible();
}

for (const width of [320, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`undoing an import has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await open(page, width, colorScheme);
      await expectAccessible(page, width);
      const undo = page.getByRole("button", { name: /^Desfazer importação de/ });
      const sheet = page.getByRole("dialog", { name: "Desfazer importação" });

      await undo.first().click();
      await expect(sheet.getByRole("heading", { name: "Voltam para Aguardando (1)" })).toBeVisible();
      await expectAccessible(page, width);
      await sheet.getByRole("button", { name: "Voltar" }).click();
      await expect(sheet).toHaveCount(0);

      await undo.nth(1).click();
      await expect(sheet.getByText(/^A comissão dele mudou:/)).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}
