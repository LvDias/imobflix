import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { go, type } from "./left-page";
import { expect, financeBooks, owner, test } from "./test";

type Schemas = components["schemas"];

const lost = (page: Page) => page.getByText("O que você digitou não foi salvo.");
const person = (id: string, name: string, more: Partial<Schemas["MemberDto"]> = {}): Schemas["MemberDto"] => ({
  id,
  name,
  email: `${id}@exemplo.com`,
  role: "assistant",
  finance_granted: false,
  is_current_user: false,
  ...more,
});
const catalog: Schemas["CatalogDto"] = { accounts: [], cards: [], categories: [], subcategories: [], ids_with_entries: [] };
const totals = { income_cents: 0, expense_cents: 0, transfers_in_cents: 0, transfers_out_cents: 0, net_cents: 0 };

async function serve(page: Page) {
  const api = {
    permissions: [...owner.workspace!.permissions, "property:read", "property:write", "property:manage"],
    role: "owner",
    books: financeBooks,
    members: [person("ana", "Ana Exemplo", { role: "owner", is_current_user: true }), person("caio", "Caio Exemplo")],
    fails: false,
  };
  await page.route("**/api/**", (route) => {
    const path = new URL(route.request().url()).pathname.replace("/api/", "");
    const list = (data: unknown[]) => route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length }, totals, books: [] } });
    if (path === "me") {
      const workspace = { ...owner.workspace!, role: api.role, permissions: api.permissions };
      return route.fulfill({ json: { data: { ...owner, properties_enabled: true, workspace } } });
    }
    if (api.fails) return route.fulfill({ status: 500, json: { error: { code: "internal", field: null, message: "Erro" } } });
    if (path === "finance/books") return route.fulfill({ json: { data: api.books } });
    if (path.endsWith("/catalog")) return route.fulfill({ json: { data: catalog } });
    if (path === "members") return list(api.members);
    if (path === "properties/places") return list([{ state: "GO", city: "Goiânia", districts: ["Centro"] }]);
    if (path === "assistant") return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "x" } } });
    return list([]);
  });
  return api;
}

const comeBack = (page: Page) => page.evaluate(() => window.dispatchEvent(new Event("focus")));
const entries = "/financeiro/lancamentos?livro=pessoal&ano=2026&mes=12&novo=1";

test("another role: the three areas left behind start over, and each says once what was lost", async ({ page }) => {
  const api = await serve(page);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto(entries);
  await type(page, { press: [], field: "Descrição", text: "Mercado inventado" });
  await go(page, "/imoveis?novo=1");
  await expect(page).toHaveURL(/imoveis/);
  await type(page, { press: [], field: "Bairro", text: "Bairro inventado" });
  await go(page, "/configuracoes/membros");
  await expect(page).toHaveURL(/membros/);
  await page.getByRole("button", { name: /Caio Exemplo/ }).filter({ visible: true }).first().click();
  await page.getByRole("dialog").filter({ visible: true }).getByRole("radio", { name: /^Corretor/ }).click();
  await go(page, "/configuracoes/perfil");
  await expect(page).toHaveURL(/perfil$/);
  await expect(page.locator("[data-slot=form-sheet-footer][data-dirty]")).toHaveCount(3);

  api.role = "assistant";
  api.fails = true;
  await comeBack(page);
  await expect(page.locator("[data-slot=form-sheet-footer][data-dirty]")).toHaveCount(0);
  await expect(page.getByText("Caio Exemplo")).toHaveCount(0);
  await expect(lost(page)).toHaveCount(0);

  for (const address of [/membros/, /imoveis/, /lancamentos/]) {
    await page.goBack();
    await expect(page).toHaveURL(address);
    await expect(lost(page)).toHaveCount(1);
    await expect(page.getByText(/Caio Exemplo|Mercado inventado/)).toHaveCount(0);
    await page.locator("[data-sonner-toast] button").click();
    await expect(lost(page)).toHaveCount(0);
  }
});

test("a book taken away while its page waits: nothing of it comes back, also when the reading fails, at 320px", async ({ page }) => {
  const api = await serve(page);
  await page.setViewportSize({ width: 320, height: 800 });
  await page.goto(entries);
  await type(page, { press: [], field: "Descrição", text: "Mercado inventado" });
  await go(page, "/financeiro/ajustes?secao=livros&livro=empresa");
  await expect(page).toHaveURL(/ajustes/);
  await expect(page.getByRole("button", { name: "Gerenciar Pessoal" })).toBeVisible();
  api.books = financeBooks.filter(({ id }) => id !== "pessoal");
  // A reading that is still on its way brings the list from before.
  await expect(async () => {
    await page.evaluate(() => window.dispatchEvent(new Event("visibilitychange")));
    await expect(page.getByRole("button", { name: "Gerenciar Pessoal" })).toHaveCount(0, { timeout: 500 });
  }).toPass();
  api.fails = true;
  await page.goBack();
  await expect(page).toHaveURL(/livro=pessoal/);
  await expect(page.getByText("Livro não encontrado").filter({ visible: true })).toBeVisible();
  await expect(page.getByText("Mercado inventado")).toHaveCount(0);
  await expectAccessible(page, 320);
});

test("somebody removed in another tab leaves the page left behind", async ({ page }) => {
  const api = await serve(page);
  await page.goto("/configuracoes/membros");
  await expect(page.getByText("Caio Exemplo").first()).toBeVisible();
  await go(page, "/configuracoes/perfil");
  await expect(page).toHaveURL(/perfil$/);
  api.fails = true;
  await page.evaluate(() => new BroadcastChannel("member-removal").postMessage(null));
  await expect(page.getByText("Caio Exemplo")).toHaveCount(0);
  await page.goBack();
  await expect(page).toHaveURL(/membros$/);
  await expect(page.getByText("Caio Exemplo")).toHaveCount(0);
  await expect(lost(page)).toHaveCount(0);
});
