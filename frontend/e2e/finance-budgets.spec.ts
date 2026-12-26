import type { Page } from "@playwright/test";
import { brandName } from "../lib/brand";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { staysTyped, type Typed } from "./left-page";
import { expect, test } from "./test";

type Schemas = components["schemas"];

const path = "/financeiro/metas?livro=empresa&ano=2026&mes=12";
const longName = "Categoria com um nome bastante comprido para caber numa tela";

const budgetUse = (
  id: string,
  name: string,
  status: Schemas["BudgetStatusDto"],
  counted: number,
  amount: number,
): Schemas["BudgetUseDto"] => ({
  budget: { id: `meta-${id}`, category_id: id, version: 1 },
  spending: { category_id: id, name, counted, settled: Math.trunc(counted / 2), is_category_removed: false },
  amount,
  remaining: amount - counted,
  percentage: (Math.trunc((counted * 1000) / amount) / 10).toFixed(1),
  status,
});

const budgets = [
  budgetUse("longa", longName, "exceeded", 99_999_999_999, 80_000_000_000),
  budgetUse("marketing", "Marketing", "attention", 84_000, 100_000),
  budgetUse("sistemas", "Sistemas", "within_limit", 20_000, 100_000),
];

const lazer = { category_id: "lazer", name: "Lazer", counted: 9_000, settled: 0, is_category_removed: false };
const removed = { ...lazer, category_id: "antiga", name: longName, is_category_removed: true };

const reserve: Schemas["ReserveDto"] = {
  months: 6,
  version: 1,
  saved: 1_800_000,
  target: {
    amount: 3_000_000,
    missing: 1_200_000,
    percentage: "60.0",
    average_expense: 500_000,
    complete_months: 12,
    covered_months: "3.5",
  },
};

async function visit(page: Page, width: number, colorScheme: "light" | "dark" = "light", start = budgets) {
  let current = start;
  await page.route("**/api/finance/books/empresa/**", async (route) => {
    const request = route.request();
    const [, resource] = new URL(request.url()).pathname.split("/books/empresa/");
    const answer = (data: unknown) => route.fulfill({ json: { data } });
    if (resource === "reserve") return answer(reserve);
    if (resource === "catalog") {
      const categories = [lazer, { category_id: "marketing", name: "Marketing" }].map(({ category_id, name }) => ({
        id: category_id,
        name,
        group: "expense",
        version: 1,
      }));
      return answer({ accounts: [], cards: [], categories, subcategories: [], ids_with_entries: [] });
    }
    if (request.method() === "POST") {
      const { amount } = request.postDataJSON();
      current = [...current, budgetUse("lazer", "Lazer", "within_limit", 9_000, amount)];
      return answer({});
    }
    if (request.method() === "DELETE") {
      current = current.filter(({ budget }) => !resource.endsWith(budget.id));
      return answer({});
    }
    const hasLazer = current.some(({ budget }) => budget.category_id === "lazer");
    return answer({
      amount: current.reduce((sum, { amount }) => sum + amount, 0),
      counted: current.reduce((sum, { spending }) => sum + spending.counted, 0),
      budgets: current,
      without_budget: hasLazer ? [removed] : [lazer, removed],
    });
  });
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
}

for (const width of [360, 768, 1024, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    const at = `${width}px ${colorScheme}`;
    const check = (page: Page) => expectAccessible(page, width);

    test(`goals, reserve and their sheets have no axe violations at ${at}`, async ({ page }) => {
      await visit(page, width, colorScheme);
      await expect(page.getByText("Estourou")).toBeVisible();
      await expect(page.getByText("Hoje cobre 3 meses e meio")).toBeVisible();
      await expect(page).toHaveTitle(`Metas · Financeiro · ${brandName}`);
      await page.getByText("Ver gastos sem meta (2)").click();
      await check(page);

      await page.getByRole("button", { name: "Editar meta de Marketing" }).click();
      const sheet = page.getByRole("dialog");
      await sheet.getByLabel("Limite por mês, em reais").fill("");
      await sheet.getByRole("button", { name: "Salvar" }).click();
      await expect(sheet.getByText("Preencha este campo.")).toBeVisible();
      await check(page);
      await page.keyboard.press("Escape");
      await expect(page.getByRole("alertdialog", { name: "Descartar o que você digitou?" })).toBeVisible();
      await page.getByRole("button", { name: "Descartar" }).click();

      await page.getByRole("button", { name: "Alterar meta" }).click();
      await expect(sheet.getByLabel("Meses de gastos")).toHaveValue("6");
      await check(page);
    });
  }
}

test("a page without goals and its sheet have no axe violations at 360px", async ({ page }) => {
  await visit(page, 360, "light", []);
  await expect(page.getByText("Nenhuma meta definida")).toBeVisible();
  await expectAccessible(page, 360);
  await page.getByRole("button", { name: "Definir meta", exact: true }).click();
  await expect(page.getByRole("dialog").getByText(/^Vale a partir de dezembro de 2026/)).toBeVisible();
  await expectAccessible(page, 360);
});

test("the keyboard defines a goal, removes it and keeps the focus", async ({ page }) => {
  await visit(page, 1280);
  await page.getByText("Ver gastos sem meta (2)").focus();
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: "Definir meta para Lazer" }).press("Enter");
  const sheet = page.getByRole("dialog", { name: "Definir meta" });
  await expect(sheet.getByLabel("Categoria")).toHaveValue("lazer");
  await sheet.getByLabel("Limite por mês, em reais").fill("300");
  await page.keyboard.press("Enter");
  await expect(page.getByText("Meta salva.")).toBeVisible();
  const heading = page.getByRole("heading", { name: "Metas do mês" });
  await expect(heading).toBeFocused();

  const edit = page.getByRole("button", { name: "Editar meta de Lazer" });
  await edit.press("Enter");
  await expect(page.getByRole("dialog", { name: "Editar meta" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(edit).toBeFocused();
  await edit.press("Enter");
  await page.getByRole("button", { name: "Remover meta" }).press("Enter");
  await page.getByRole("alertdialog").getByRole("button", { name: "Remover meta" }).press("Enter");
  await expect(page.getByText("Meta removida.")).toBeVisible();
  await expect(edit).toHaveCount(0);
  await expect(heading).toBeFocused();
});

const kept: Typed[] = [
  { start: "", press: [/^Editar meta de/], field: "Limite por mês, em reais", text: "123,00" },
  { start: "", press: ["Alterar meta"], field: /^Meses de gastos/, text: "7" },
];
for (const typed of kept) {
  const { start, press, field } = typed;
  test(`what was typed is there after 6 minutes on another page: ${[start, ...press, field].join(" ")}`, async ({ page }) => {
    await page.clock.install();
    await visit(page, 1280, "light");
    await staysTyped(page, typed);
  });
}
