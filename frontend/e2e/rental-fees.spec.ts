import type { Page } from "@playwright/test";
import { brandName } from "../lib/brand";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];
type RentalFee = Schemas["RentalFeeDto"];

const path = "/financeiro/taxas-de-aluguel";
const id = (number: number) => `0193e0a0-0000-7000-8000-${String(number).padStart(12, "0")}`;
const fee = (number: number, more: Partial<RentalFee> = {}): RentalFee => ({
  id: id(number),
  status: "to_review",
  kind: "administration",
  property_code: "IM-0042",
  month: "2026-12",
  happened_on: "2026-12-10",
  amount: 99_999_999_999,
  ...more,
});
const inBook = {
  confirmed_amount: 99_999_999_999,
  book: { id: "empresa", name: "Imobiliária com um nome bastante comprido para caber" },
  entry_on: "2026-12-10",
};
const lists: Record<string, RentalFee[]> = {
  to_review: [fee(1), fee(2, { kind: "brokerage", property_code: "IM-0043" })],
  issues: [fee(3, { ...inBook, status: "issue", amount: 0, kind: null, property_code: null, month: null, happened_on: null })],
  confirmed: [fee(4, { ...inBook, status: "confirmed" }), fee(5, { status: "confirmed", confirmed_amount: 25_000 })],
  discarded: [fee(6, { status: "discarded" })],
};

async function visit(page: Page, { search = "", width = 1280, isOn = true } = {}) {
  await page.clock.setFixedTime(new Date("2026-12-22T15:00:00Z"));
  await page.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, rental_fees_enabled: isOn } } }));
  await page.route("**/api/finance/books/*/catalog", (route) =>
    route.fulfill({
      json: {
        data: {
          accounts: [{ id: id(80), name: "Conta Exemplo", version: 1 }],
          cards: [],
          categories: [{ id: id(90), name: "Outras receitas", group: "income", version: 1 }],
          subcategories: [],
          ids_with_entries: [],
        } satisfies Schemas["CatalogDto"],
      },
    }),
  );
  await page.route("**/api/finance/commissions?*", (route) =>
    route.fulfill({
      json: {
        data: [],
        meta: { page: 1, per_page: 1, total: 0 },
        counts: { to_review: 0, issues: 0 },
      } satisfies Schemas["CommissionListResponse"],
    }),
  );
  await page.route("**/api/finance/rental-fees?*", (route) => {
    const data = lists[new URL(route.request().url()).searchParams.get("view") ?? ""];
    return route.fulfill({
      json: {
        data,
        meta: { page: 1, per_page: 20, total: data.length },
        counts: { to_review: 2, issues: 1 },
      } satisfies Schemas["RentalFeeListResponse"],
    });
  });
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(`${path}${search}`);
}

const sheetOf = (page: Page) => page.getByRole("dialog", { name: "Confirmar taxa" });

for (const width of [360, 1280]) {
  test(`the lists and the sheet have no axe violations and fit at ${width}px`, async ({ page }) => {
    for (const [slug, text] of [
      ["a-revisar", "IM-0043 · dezembro de 2026"],
      ["pendencias", "O valor mudou na locação"],
      ["confirmadas", "Você disse que já estava no Financeiro."],
      ["descartadas", "Não entra no Financeiro."],
    ]) {
      await visit(page, { search: `?ver=${slug}`, width });
      await expect(page.getByText(text)).toBeVisible();
      await expect(page).toHaveTitle(`Taxas de aluguel · Financeiro · ${brandName}`);
      await expectAccessible(page, width);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
    }
    await visit(page, { width });
    await page.getByRole("button", { name: /^Confirmar: Taxa/ }).click();
    await expect(sheetOf(page).getByLabel("Categoria")).toBeVisible();
    await expectAccessible(page, width);
  });

  test(`confirms with the keyboard after the question about the same money at ${width}px`, async ({ page }) => {
    await visit(page, { width });
    const bodies: Schemas["ConfirmRentalFeeBody"][] = [];
    await page.route("**/api/finance/rental-fees/*/confirmation", (route) => {
      bodies.push(route.request().postDataJSON());
      if (bodies.length > 1) return route.fulfill({ json: { data: fee(1, { ...inBook, status: "confirmed" }) } });
      const similar_income = {
        id: id(70),
        amount: 99_999_999_999,
        date: "2026-12-11",
        description: "Pix inventado",
        status: "settled",
        count: 1,
      };
      return route.fulfill({
        status: 409,
        json: { error: { code: "similar_income", message: "Já existe uma receita deste valor.", field: null, similar_income } },
      });
    });
    const opener = page.getByRole("button", { name: /^Confirmar: Taxa/ });
    await opener.press("Enter");
    await sheetOf(page).getByLabel("Categoria").selectOption(id(90));
    await sheetOf(page).getByRole("button", { name: "Confirmar taxa" }).press("Enter");
    const question = sheetOf(page).getByRole("group", { name: "Este dinheiro já está no livro?" });
    await expect(question).toBeFocused();
    await expectAccessible(page, width);
    await question.getByRole("button", { name: "É outro dinheiro" }).press("Enter");
    await expect(page.getByText("Taxa confirmada.")).toBeVisible();
    await expect(sheetOf(page)).toHaveCount(0);
    // This simulation keeps the review in the list.
    await expect(opener).toBeFocused();
    expect(bodies).toHaveLength(2);
    expect(bodies[0]).toMatchObject({ date: "2026-12-10", amount: 99_999_999_999 });
    expect(bodies[1].similar_income_id).toBe(id(70));
  });
}

test("with the reviews off there is no page and no item in the menu", async ({ page }) => {
  let asked = 0;
  await visit(page, { isOn: false });
  page.on("request", (request) => {
    if (request.url().includes("/rental-fees")) asked += 1;
  });
  await expect(page.getByRole("heading", { level: 1, name: "Página não encontrada" })).toBeVisible();
  await page.goto("/financeiro/comissoes");
  await page.getByRole("button", { name: "Mais em Financeiro" }).click();
  await expect(page.getByRole("link", { name: "Comissões" })).toBeVisible();
  await expect(page.getByRole("link", { name: /^Taxas de aluguel/ })).toHaveCount(0);
  expect(asked).toBe(0);
});
