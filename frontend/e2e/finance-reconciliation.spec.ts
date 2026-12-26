import type { Page } from "@playwright/test";
import { brandName } from "../lib/brand";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expectNothingLost, largeText } from "./large-text";
import { expect, financeBooks, successStatus, test } from "./test";

type Schemas = components["schemas"];
type Row = Schemas["ReconciledEntryDto"];

const path = "/financeiro/conciliacao";
const fromImport = "?livro=empresa&ano=2026&mes=12";
const most = 99_999_999_999;
const income = "0193e0a0-0000-7000-8000-000000000001";
const longText = "PIX recebido com uma descrição bastante comprida, como as que vêm no extrato do banco";

const entry = (id: string, more: Partial<Schemas["EntryDto"]> = {}): Schemas["EntryDto"] => ({
  id,
  version: 1,
  date: "2026-12-18",
  description: `Lançamento ${id}`,
  group: "withdrawal",
  category: { id: "retiradas", name: "Retiradas dos sócios" },
  payment_method: "pix",
  amount: 600_000,
  status: "settled",
  frequency: "once",
  origin: "statement",
  is_linked: false,
  has_hidden_side: false,
  ...more,
});
const received = (id: string, more: Partial<Schemas["EntryDto"]> = {}) =>
  entry(id, { group: "income", category: { id: income, name: "Outras receitas" }, date: "2026-12-20", ...more });

const first: Row = {
  entry: entry("um", { amount: most, description: longText }),
  suggestions: [received("p1", { description: longText }), received("p2", { date: "2026-12-18" })],
};
const second: Row = { entry: entry("dois", { group: "contribution" }), suggestions: [] };
const pairs: Row[] = [
  {
    entry: entry("par", { amount: most, description: longText }),
    suggestions: [],
    counterpart: {
      transfer_id: "t",
      transfer_version: "v1",
      book: { id: "pessoal", name: "Pessoal" },
      entry: received("outro", { amount: most, description: longText }),
    },
  },
  { entry: entry("fechado", { description: "Transferência com outro livro", has_hidden_side: true }), suggestions: [] },
];

async function answerReconciliation(page: Page) {
  let unpaired = [first, second];
  const sum = { total: most * 9, paired: most, unpaired: most * 8 };
  await page.route("**/api/finance/reconciliation?*", (route) => {
    const isPaired = new URL(route.request().url()).searchParams.get("paired") === "true";
    const data = isPaired ? pairs : unpaired;
    return route.fulfill({
      json: {
        data,
        meta: { page: 1, per_page: 20, total: data.length },
        totals: { withdrawal: sum, contribution: sum, paired_count: pairs.length, unpaired_count: unpaired.length },
      } satisfies Schemas["ReconciliationResponse"],
    });
  });
  await page.route("**/api/finance/books/pessoal/catalog", (route) =>
    route.fulfill({
      json: {
        data: {
          accounts: [{ id: "banco", name: "Banco com um nome bastante comprido para caber", version: 1 }],
          cards: [],
          categories: [{ id: income, name: "Outras receitas", group: "income", version: 1 }],
          subcategories: [],
          ids_with_entries: [],
        } satisfies Schemas["CatalogDto"],
      },
    }),
  );
  await page.route(/\/api\/finance\/(pairs|missing-sides|transfers\/t\/pair\?.*)$/, (route) => {
    unpaired = route.request().method() === "DELETE" ? [first, second] : [second];
    return route.fulfill({ status: successStatus(route.request()), json: { data: { id: "t", version: "v1" } } });
  });
}

async function visit(page: Page, search: string, width: number, colorScheme: "light" | "dark" = "light") {
  await answerReconciliation(page);
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(`${path}${search}`);
  await expect(page.getByRole("heading", { level: 1, name: "Conciliação" })).toBeVisible();
  await expect(page).toHaveTitle(`Conciliação · Financeiro · ${brandName}`);
}

const button = (page: Page, name: string | RegExp) => page.getByRole("button", { name, exact: true });
const row = (page: Page, name: string) => page.getByRole("heading", { level: 3, name });
const pairWithTwo = "Parear com Lançamento p2, 18/12/2026";

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    const at = `${width}px ${colorScheme}`;

    test(`the lists have no axe violations at ${at}`, async ({ page }) => {
      await visit(page, fromImport, width, colorScheme);
      await expect(row(page, longText)).toBeVisible();
      await expectAccessible(page, width);
      await page.getByRole("link", { name: "Pareados (2)" }).click();
      await expect(page).toHaveURL(/ver=pareados/);
      await button(page, /^Desfazer par de/).click();
      await expect(page.getByRole("alertdialog", { name: "Desfazer o par?" })).toBeVisible();
      await expectAccessible(page, width);
      await button(page, "Cancelar").click();
      await expectAccessible(page, width);
    });

    test(`the missing side and the notice of a pair have no axe violations at ${at}`, async ({ page }) => {
      await visit(page, fromImport, width, colorScheme);
      await button(page, /^Criar o lado que falta de PIX/).click();
      const sheet = page.getByRole("dialog", { name: "Criar o lado que falta" });
      await expect(sheet.getByLabel("Categoria")).toHaveValue(income);
      await expectAccessible(page, width);
      await sheet.getByLabel("Descrição").fill("");
      await button(page, "Criar e parear").click();
      await expect(sheet.getByText("Preencha este campo.")).toBeVisible();
      await expectAccessible(page, width);
      await button(page, "Cancelar").click();
      await button(page, "Descartar").click();
      await expect(sheet).toBeHidden();
      await expect(button(page, /^Criar o lado que falta de PIX/)).toBeFocused();
      await button(page, pairWithTwo).click();
      await expect(page.getByText("Lançamentos pareados.")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`someone without a personal book has no axe violations at ${at}`, async ({ page }) => {
      await page.route("**/api/finance/books", (route) => route.fulfill({ json: { data: financeBooks.slice(0, 1) } }));
      await visit(page, fromImport, width, colorScheme);
      await expect(page.getByRole("link", { name: "Criar livro pessoal" })).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

for (const width of [360, 768, 1024, 1280]) {
  test(`the largest amounts fit with room to spare at ${width}px`, async ({ page }) => {
    for (const search of [fromImport, `${fromImport}&ver=pareados`]) {
      await visit(page, search, width);
      await expect(row(page, longText)).toBeVisible();
      await page.addStyleTag({ content: "main * { letter-spacing: 0.04em !important; }" });
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
      const outside = await page.evaluate(() =>
        [...document.querySelectorAll("main li, main dl")]
          .filter((box) => box.scrollWidth > box.clientWidth)
          .map((box) => box.textContent),
      );
      expect(outside).toEqual([]);
    }
  });
}

for (const isLarge of [false, true]) {
  test(`the nearest pairs come first and the keyboard opens the others at ${isLarge ? "320px with large text" : "360px"}`, async ({ page }) => {
    const width = isLarge ? 320 : 360;
    if (isLarge) await largeText(page);
    const suggestions = Array.from({ length: 5 }, (_, index) => received(`p${index}`, { description: index ? `Pix ${index}` : longText }));
    await visit(page, fromImport, width);
    await page.route("**/api/finance/reconciliation?*", (route) =>
      route.fulfill({
        json: {
          data: [{ entry: first.entry, suggestions }],
          totals: { withdrawal: { total: most, paired: 0, unpaired: most }, contribution: { total: 0, paired: 0, unpaired: 0 }, paired_count: 0, unpaired_count: 1 },
          meta: { page: 1, per_page: 20, total: 1 },
        } satisfies Schemas["ReconciliationResponse"],
      }),
    );
    await page.reload();
    const pairs = button(page, /^Parear com/);
    await expect(pairs).toHaveCount(3);
    await expectAccessible(page, width);
    await button(page, /^Ver mais 2 parecidos com/).press("Enter");
    await expect(pairs).toHaveCount(5);
    await expect(button(page, /^Parear com Pix 3/)).toBeFocused();
    if (isLarge) await expectNothingLost(page);
    await expectAccessible(page, width);
  });
}

test("the keyboard pairs, lands on the next entry and undoes from the notice", async ({ page }) => {
  await visit(page, fromImport, 1280);
  await button(page, pairWithTwo).focus();
  await page.keyboard.press("Enter");
  await expect(row(page, "Lançamento dois")).toBeFocused();
  await expect(row(page, longText)).toBeHidden();
  await button(page, "Desfazer").click();
  await expect(page.getByText("Par desfeito.")).toBeVisible();
  await expect(row(page, longText)).toBeVisible();
});

test("the lists and the years keep both books in the address", async ({ page }) => {
  await visit(page, fromImport, 360);
  await expect(page).toHaveURL(/pessoal=pessoal/);
  await page.getByRole("link", { name: "Pareados (2)" }).click();
  await expect(page).toHaveURL(/ver=pareados/);
  await button(page, "Ano anterior").click();
  await expect(page).toHaveURL(/ano=2025/);
  const { searchParams } = new URL(page.url());
  expect(Object.fromEntries(searchParams)).toMatchObject({ livro: "empresa", pessoal: "pessoal", ver: "pareados" });
});

test("the link of the import opens the pairs of the same company book and the year imported", async ({ page }) => {
  const [importId, withdrawals] = ["0193e0a0-0000-7000-8000-000000000090", "0193e0a0-0000-7000-8000-000000000002"];
  const bank = { id: "0193e0a0-0000-7000-8000-000000000003", name: "Banco Exemplo" };
  const reads: Record<string, string>[] = [];
  page.on("request", (request) => {
    const url = new URL(request.url());
    if (url.pathname === "/api/finance/reconciliation") reads.push(Object.fromEntries(url.searchParams));
  });
  await answerReconciliation(page);
  await page.route("**/api/finance/books/empresa/catalog", (route) =>
    route.fulfill({
      json: {
        data: {
          accounts: [{ ...bank, version: 1 }],
          cards: [],
          categories: [{ id: withdrawals, name: "Retiradas dos sócios", group: "withdrawal", version: 1 }],
          subcategories: [],
          ids_with_entries: [],
        } satisfies Schemas["CatalogDto"],
      },
    }),
  );
  await page.route(/\/statement-imports\/.*$/, (route) =>
    route.fulfill({
      json: {
        data: new URL(route.request().url()).pathname.endsWith("/confirmation")
          ? { entries: 1, settled_entries: 0, newest_on: "2025-12-18", other_amounts: [] }
          : {
              id: importId,
              format: "ofx",
              account: bank,
              expires_at: "2027-01-01T12:00:00Z",
              lines: [
                { number: 1, date: "2025-12-18", description: "Saque", amount: 600_000, direction: "out", situation: "new" },
              ],
            },
      },
    }),
  );
  await page.goto(`/financeiro/importar?livro=empresa&ano=2026&mes=12&importacao=${importId}`);
  await page.getByLabel(/^Categoria de Saque/).selectOption(withdrawals);
  await button(page, "Importar 1 lançamento").click();
  await page.getByRole("link", { name: "Conciliar com o livro pessoal" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Conciliação" })).toBeVisible();
  await expect(row(page, longText)).toBeVisible();
  expect(reads[0]).toMatchObject({ company_book: "empresa", personal_book: "pessoal", year: "2025", paired: "false" });
  await expect(page).toHaveURL(/pessoal=pessoal/);
  expect(Object.fromEntries(new URL(page.url()).searchParams)).toMatchObject({ livro: "empresa", ano: "2025" });
});
