import type { Page } from "@playwright/test";
import { brandName } from "../lib/brand";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { staysTyped, type Typed } from "./left-page";
import { expect, financeBooks, test } from "./test";

type Schemas = components["schemas"];

const path = "/financeiro/ajustes";
const longName = "Conta com um nome bastante comprido para caber numa tela";

const catalog: Schemas["CatalogDto"] = {
  accounts: [
    { id: "conta", name: "Conta Exemplo", bank: "Banco Inventado", last_digits: "0042", version: 1 },
    { id: "outra", name: longName, version: 1 },
  ],
  cards: [{ id: "cartao", name: "Cartão Azul", limit: 500_000, closing_day: 5, due_day: 12, version: 1 }],
  categories: [
    { id: "vendas", name: "Vendas diretas", group: "income", version: 1 },
    { id: "aluguel", name: "Aluguel", group: "expense", version: 1 },
    { id: "reserva", name: "Reserva", group: "investment", risk: "low", version: 1 },
  ],
  subcategories: [
    { id: "sala", name: "Sala comercial", category: "aluguel", version: 1 },
    { id: "geral", name: "Vale para tudo", category: null, version: 1 },
  ],
  ids_with_entries: ["aluguel"],
};

const balances: Schemas["OpeningBalanceDto"][] = [
  { year: 2026, source: "carried", amount: { counted: -150_000, settled: -120_000 }, version: null },
  { year: 2025, source: "typed", amount: { counted: 80_000, settled: 80_000 }, version: 6 },
];

async function open(page: Page, search: string, width: number, colorScheme: "light" | "dark" = "light") {
  let books = financeBooks;
  await page.route("**/api/finance/**", async (route) => {
    const request = route.request();
    const [, resource] = new URL(request.url()).pathname.split("/api/finance/");
    if (request.method() === "POST" && resource === "books") {
      const { name, kind } = request.postDataJSON();
      const book = { id: "novo", name, kind, version: 1, member_ids: [] };
      books = [...books, book];
      return route.fulfill({ status: 201, json: { data: book } });
    }
    const data = {
      books,
      members: [{ id: "bia", name: "Bia Exemplo" }],
      "starting-categories": [
        { name: "Vendas diretas", group: "income" },
        { name: "Marketing", group: "expense" },
      ],
    }[resource];
    if (data) return route.fulfill({ json: { data } });
    if (resource.endsWith("/catalog")) return route.fulfill({ json: { data: catalog } });
    if (resource.endsWith("/opening-balances")) return route.fulfill({ json: { data: balances } });
    return route.fulfill({ json: { data: {} } });
  });
  await page.route("**/api/members?**", (route) =>
    route.fulfill({
      json: { data: [{ id: "bia", role: "finance" }], meta: { page: 1, per_page: 100, total: 1 } },
    }),
  );
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(`${path}${search}`);
  await expect(page.locator("h1")).toBeVisible();
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    const at = `${width}px ${colorScheme}`;
    const check = (page: Page) => expectAccessible(page, width);
    const openSheet = async (page: Page, button: string, sheet = button) => {
      await page.getByRole("button", { name: button, exact: true }).click();
      await expect(page.getByRole("dialog", { name: sheet })).toBeVisible();
    };
    const closeSheet = async (page: Page) => {
      await page.keyboard.press("Escape");
      await expect(page.getByRole("dialog")).toHaveCount(0);
    };

    test(`the list and the books have no axe violations at ${at}`, async ({ page }) => {
      await open(page, "", width, colorScheme);
      await expect(page).toHaveTitle(`Ajustes · Financeiro · ${brandName}`);
      await check(page);
      await page.getByRole("link", { name: /^Livros e acesso/ }).click();
      await expect(page.getByRole("heading", { name: "Livros e acesso" })).toBeFocused();
      await expect(page.getByText("Pessoal (PF) · Só você")).toBeVisible();
      await check(page);
      await openSheet(page, "Gerenciar Pessoal", "Pessoal");
      await page.getByRole("checkbox", { name: "Bia Exemplo · Financeiro" }).check();
      await expect(page.getByText(/Este é um livro pessoal/)).toBeVisible();
      await check(page);
      await page.keyboard.press("Escape");
      await page.getByRole("button", { name: "Descartar" }).click();
      await openSheet(page, "Criar livro");
      await page.getByRole("radio", { name: "Empresa (PJ)" }).check();
      await page.getByRole("button", { name: "Ver as 2 categorias" }).click();
      await expect(page.getByRole("checkbox", { name: "Marketing" })).toBeChecked();
      await check(page);
    });

    test(`accounts and cards have no axe violations at ${at}`, async ({ page }) => {
      await open(page, "?secao=contas", width, colorScheme);
      await expect(page.getByRole("button", { name: longName })).toBeVisible();
      await check(page);
      await openSheet(page, "Conta Exemplo");
      await page.getByLabel("Últimos 4 dígitos (opcional)").fill("123456");
      await page.keyboard.press("Enter");
      await expect(page.getByText("Informe só os 4 últimos dígitos.")).toBeVisible();
      await check(page);
      await open(page, "?secao=cartoes", width, colorScheme);
      await openSheet(page, "Cartão Azul");
      await check(page);
      await page.getByRole("button", { name: "Excluir" }).click();
      await expect(page.getByRole("alertdialog", { name: "Excluir Cartão Azul?" })).toBeVisible();
      await check(page);
    });

    test(`categories and opening balances have no axe violations at ${at}`, async ({ page }) => {
      await open(page, "?secao=categorias", width, colorScheme);
      await expect(page.getByRole("button", { name: "Aluguel" })).toBeVisible();
      await check(page);
      await openSheet(page, "Aluguel");
      await expect(page.getByText(/Esta categoria tem lançamentos/)).toBeVisible();
      await check(page);
      await closeSheet(page);
      await openSheet(page, "Nova categoria");
      await page.getByLabel("Grupo").selectOption({ label: "Investimento" });
      await expect(page.getByLabel("Risco")).toBeVisible();
      await check(page);
      await open(page, "?secao=saldo-inicial", width, colorScheme);
      await expect(page.getByText("Veio do saldo de dezembro de 2025")).toBeVisible();
      await check(page);
      await openSheet(page, "Alterar saldo inicial de 2025", "Saldo inicial de 2025");
      await expect(page.getByRole("button", { name: "Voltar ao calculado" })).toBeVisible();
      await check(page);
    });
  }
}

test("creating a book leads to its summary and closes the sheet", async ({ page }) => {
  await open(page, "?secao=livros&novo=1", 360);
  const sheet = page.getByRole("dialog", { name: "Criar livro" });
  await sheet.getByRole("radio", { name: "Pessoal (PF)" }).check();
  await expect(sheet.getByLabel("Nome do livro")).toHaveValue("Pessoal");
  await sheet.getByLabel("Nome do livro").press("Enter");
  await expect(page).toHaveURL(/\/financeiro\?livro=novo$/);
  await expect(page.getByText("Livro criado.")).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("the keyboard opens a sheet, gets its focus back and announces another book", async ({ page }) => {
  await open(page, "?secao=contas", 1280);
  const account = page.getByRole("button", { name: "Conta Exemplo" });
  await account.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "Conta Exemplo" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(account).toBeFocused();
  const picker = page.getByRole("combobox", { name: "Livro" });
  await picker.focus();
  await picker.selectOption({ label: "Pessoal · Pessoal (PF)" });
  await expect(page).toHaveURL(/secao=contas/);
  await expect(page.getByRole("status").filter({ hasText: "Mostrando o livro Pessoal." })).toHaveCount(1);
  await expect(picker).toBeFocused();
});

const kept: Typed[] = [
  { start: "?secao=contas", press: ["Conta Exemplo"], field: "Nome da conta bancária", text: "Texto digitado" },
  { start: "?secao=contas", press: ["Nova conta bancária"], field: "Nome da conta bancária", text: "Texto digitado" },
  { start: "?secao=cartoes", press: ["Novo cartão"], field: /^Nome do cartão/, text: "Texto digitado" },
  { start: "?secao=categorias", press: ["Nova categoria"], field: "Nome", text: "Texto digitado" },
  { start: "?secao=categorias", press: ["Nova subcategoria"], field: "Nome", text: "Texto digitado" },
  { start: "?secao=categorias", press: ["Aluguel"], field: "Nome", text: "Texto digitado" },
  { start: "?secao=saldo-inicial", press: ["Alterar saldo inicial de 2025"], field: "Valor em reais", text: "123,00" },
  { start: "?secao=livros&novo=1", press: [], field: "Nome do livro", text: "Texto digitado" },
  { start: "?secao=livros", press: [/^Gerenciar /], field: "Nome do livro", text: "Texto digitado" },
];
for (const typed of kept) {
  const { start, press, field } = typed;
  test(`what was typed is there after 6 minutes on another page: ${[start, ...press, field].join(" ")}`, async ({ page }) => {
    await page.clock.install();
    await open(page, start, 1280);
    await staysTyped(page, typed);
  });
}
