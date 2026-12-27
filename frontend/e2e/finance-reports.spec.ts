import { readFile } from "node:fs/promises";
import type { Page } from "@playwright/test";
import { brandName } from "../lib/brand";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, test } from "./test";
import { openAll } from "./record-rows";

type Schemas = components["schemas"];
type Totals = Schemas["TotalsDto"];
type Group = Schemas["EntryGroupDto"];

const plus = (a: Totals, b: Totals, sign = 1) => ({ counted: a.counted + sign * b.counted, settled: a.settled + sign * b.settled });
const both = (counted: number, settled = counted): Totals => ({ counted, settled });

function statement(groups: Record<Group, Totals>, before: Totals): Schemas["StatementDto"] {
  const result = plus(groups.income, groups.expense, -1);
  const balance = [groups.redemption, groups.contribution].reduce(
    (sum, part) => plus(sum, part),
    plus(plus(result, groups.investment, -1), groups.withdrawal, -1),
  );
  return { ...groups, result, balance, accumulated: plus(before, balance) };
}

const groupsOf = (month: number): Record<Group, Totals> => ({
  income: both(900_000 + month * 40_000, 850_000 + month * 30_000),
  expense: both(620_000 + (month % 4) * 230_000, 600_000),
  investment: both(month % 3 ? 0 : 200_000),
  redemption: both(month === 7 ? 150_000 : 0),
  contribution: both(month === 5 ? 700_000 : 0),
  withdrawal: both(350_000),
});

const opening_balance: Schemas["OpeningBalanceDto"] = { year: 2026, source: "carried", amount: both(-250_000, -310_000), version: null };

const months: Schemas["CashFlowMonthDto"][] = [];
for (let month = 1; month <= 12; month++) {
  const before = months.at(-1)?.statement.accumulated ?? opening_balance.amount;
  months.push({ month, statement: statement(groupsOf(month), before) });
}
const groupNames: Group[] = ["income", "expense", "investment", "redemption", "contribution", "withdrawal"];
const yearGroups = Object.fromEntries(
  groupNames.map((group) => [group, months.reduce((sum, month) => plus(sum, month.statement[group]), both(0))]),
) as Record<Group, Totals>;
const year = statement(yearGroups, opening_balance.amount);

const categories: Schemas["CategoryTotalDto"][] = [
  "Pessoas",
  "Marketing e anúncios em portais de imóveis de todo o estado",
  "Administrativo",
  "Governo",
  "Ferramentas",
  "Logística",
  "Eventos",
  "Cursos",
  "Brindes",
  "Outros",
].map((name, index) => ({
  category_id: `categoria-${index}`,
  name,
  group: "expense",
  totals: index === 0 ? both(350_000) : both(30_000, 20_000),
}));

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark" = "light", hasEntries = true) {
  await page.clock.setFixedTime(new Date("2026-12-22T15:00:00Z"));
  await page.route(/\/api\/finance\/books\/[^/]+\/summary\?/, (route) => {
    const month = Number(new URL(route.request().url()).searchParams.get("month"));
    const data: Schemas["SummaryDto"] = {
      has_entries: hasEntries,
      opening_balance,
      month: { statement: months[month - 1].statement, categories: hasEntries ? categories : [] },
      year: { statement: year, categories },
    };
    return route.fulfill({ json: { data } });
  });
  await page.route(/\/api\/finance\/books\/[^/]+\/cash-flow\?/, (route) =>
    route.fulfill({ json: { data: { opening_balance, months, year } satisfies Schemas["CashFlowDto"] } }),
  );
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the summary has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await open(page, "/financeiro", width, colorScheme);
      await expect(page).toHaveTitle(`Resumo · Financeiro · ${brandName}`);
      await expect(page.getByRole("heading", { name: "Dezembro de 2026" })).toBeVisible();
      await expectAccessible(page, width);
      await openAll(page);
      await expect(page.getByRole("img", { name: /^Receitas e gastos por mês em 2026/ })).toBeVisible();
      await page.getByText("Outras (2)").click();
      await expect(page.getByText("Brindes", { exact: true })).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`an empty book has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await open(page, "/financeiro", width, colorScheme, false);
      await expect(page.getByText("Este livro ainda está vazio")).toBeVisible();
      await expect(page.getByText("Nenhum gasto neste mês", { exact: true })).toBeVisible();
      await openAll(page);
      await expect(page.getByText("Nenhum gasto neste mês.")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`the cash flow has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await open(page, "/financeiro/fluxo-de-caixa", width, colorScheme);
      await expect(page).toHaveTitle(`Fluxo de caixa · Financeiro · ${brandName}`);
      await expect(page.getByRole("img", { name: /^Saldo acumulado em 2026/ })).toBeVisible();
      await expect(page.getByText("(mês atual)")).toBeVisible();
      await expect(page.getByRole("img", { name: /^Saldo acumulado/ }).getByText("R$ 0", { exact: true })).toBeVisible();
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Ver em tabela" }).click();
      await expectAccessible(page, width);
    });
  }
}

for (const width of [360, 1280]) {
  test(`the amounts beside the charts are whole at ${width}px`, async ({ page }) => {
    for (const path of ["/financeiro", "/financeiro/fluxo-de-caixa"]) {
      await open(page, path, width);
      if (path === "/financeiro") await page.getByRole("button", { name: /^Receitas e gastos por mês/ }).click();
      const chart = page.getByRole("img", { name: /em 2026/ });
      await expect(chart.getByText("R$ 0", { exact: true })).toBeVisible();
      await page.evaluate(() => document.fonts.ready.then(() => {}));
      const room = await chart.evaluate((svg) => {
        const labels = [...svg.querySelectorAll("text")].filter(({ textContent }) => textContent?.includes("R$"));
        return Math.min(...labels.map((label) => label.getBoundingClientRect().left)) - svg.getBoundingClientRect().left;
      });
      expect(room).toBeGreaterThanOrEqual(0);
    }
  });
}

// Only the built site loads ahead: with `pnpm dev` the next two do not open the page. The network goes quiet once before the
// menu starts to load, so this waits for a second in which nothing new came.
async function openWithTheMenuLoadedAhead(page: Page) {
  await open(page, "/", 360);
  const link = page.getByRole("navigation", { name: "Principal" }).getByRole("link", { name: "Financeiro" });
  await expect(link).toBeVisible();
  let last = -1;
  await expect
    .poll(
      async () => {
        const before = last;
        last = await page.evaluate(() => performance.getEntriesByType("resource").length);
        return last === before;
      },
      { intervals: [1_000], timeout: 15_000 },
    )
    .toBe(true);
  return link;
}

test("without internet the menu still opens the page, and its numbers come with the connection", async ({ page, context }) => {
  const link = await openWithTheMenuLoadedAhead(page);
  await context.setOffline(true);
  await link.click();
  await expect(page.getByRole("heading", { level: 1, name: "Resumo" })).toBeVisible();
  const notice = page.getByRole("alert").filter({ hasText: "Sem conexão. Os dados são atualizados quando a internet voltar." });
  await expect(notice).toBeVisible();
  await context.setOffline(false);
  await expect(notice).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "Dezembro de 2026" })).toBeVisible();
});

test("without the file of the chart the page opens with its numbers, and the chart opens on another try", async ({ page }) => {
  const link = await openWithTheMenuLoadedAhead(page);
  // Loaded ahead, the page does not need the connection: if the chart came with it, there would be no failure below.
  await page.route("**/_next/static/chunks/**", (route) => route.abort());
  await link.click();
  await expect(page.getByRole("heading", { name: "Dezembro de 2026" })).toBeVisible();
  await expect(page.getByText("Recebido em dezembro de 2026", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: /^Receitas e gastos por mês/ }).click();
  const failure = page.getByRole("alert").filter({ hasText: "Não foi possível abrir o gráfico." });
  await expect(failure).toBeVisible();
  await expectAccessible(page, 360);

  await page.unroute("**/_next/static/chunks/**");
  await failure.getByRole("button", { name: "Tentar novamente" }).click();
  await expect(page.getByRole("img", { name: /^Receitas e gastos por mês em 2026/ })).toBeVisible();
  await expect(failure).toHaveCount(0);
  await expect(page.getByText(/^O total soma/).filter({ visible: true })).toBeFocused();
});

test("both columns of the statements and the balances of the cash flow are in sight at 1024px", async ({ page }) => {
  await open(page, "/financeiro", 1024);
  await openAll(page);
  const cutOff = (name: string) =>
    page.getByRole("table", { name }).evaluate((table) => table.scrollWidth - (table.parentElement?.clientWidth ?? 0));
  await expect(page.getByRole("table", { name: "Dezembro de 2026" })).toBeVisible();
  expect(await cutOff("Dezembro de 2026")).toBeLessThanOrEqual(0);
  expect(await cutOff("Ano de 2026")).toBeLessThanOrEqual(0);
  await open(page, "/financeiro/fluxo-de-caixa", 1024);
  await expect(page.getByRole("columnheader", { name: "Acumulado" })).toBeInViewport({ ratio: 1 });
});

test("the keyboard goes from the cash flow to a month and from a number to its entries", async ({ page }) => {
  await open(page, "/financeiro/fluxo-de-caixa", 1280);
  const settled = page.getByRole("radio", { name: "Só efetivado" });
  await page.getByRole("radio", { name: "Total" }).focus();
  // The option is only marked while the arrow is held.
  await page.keyboard.down("ArrowRight");
  await expect(settled).toBeChecked();
  await page.keyboard.up("ArrowRight");
  await expect(page).toHaveURL(/valores=efetivado/);
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Baixar em planilha" })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("region", { name: "Fluxo de caixa de 2026" })).toBeFocused();

  await page.getByRole("link", { name: /^Março ?, ver resumo$/ }).focus();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/financeiro\?livro=empresa&ano=2026&mes=3$/);
  await expect(page.getByRole("heading", { level: 1, name: "Resumo" })).toBeFocused();
  await page.getByRole("button", { name: /^Março de 2026/ }).focus();
  await page.keyboard.press("Enter");
  const number = page.getByRole("table", { name: "Março de 2026" }).getByRole("link", { name: /^Gastos, total, menos R\$ 13\.100,00 ?, ver lançamentos$/ });
  await expect(number).toHaveAttribute("href", /lancamentos\?livro=empresa&ano=2026&mes=3&grupo=gasto&situacao=contados$/);
  expect((await number.boundingBox())?.height).toBeGreaterThanOrEqual(24);
});

for (const width of [360, 1280]) {
  test(`who opens a row and follows a number finds the row open on the way back at ${width}px`, async ({ page }) => {
    await open(page, "/financeiro", width);
    await page.route(/\/api\/finance\/books\/[^/]+\/(entries|catalog)/, (route) =>
      route.fulfill({
        json: route.request().url().includes("catalog")
          ? { data: { accounts: [], cards: [], categories: [], subcategories: [] } }
          : { data: [], meta: { page: 1, per_page: 20, total: 0 }, totals: {} },
      }),
    );
    const month = page.getByRole("button", { name: /^Dezembro de 2026/ });
    const year = page.getByRole("button", { name: /^Ano de 2026/ });
    await month.click();
    await page.getByRole("link", { name: /^Gastos, total/ }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Lançamentos" })).toBeVisible();
    await page.goBack();
    await expect(page.getByRole("heading", { level: 1, name: "Resumo" })).toBeVisible();
    await expect(month).toHaveAttribute("aria-expanded", "true");
    await expect(year).toHaveAttribute("aria-expanded", "false");
    await expect(page.getByRole("link", { name: /^Gastos, total/ })).toBeVisible();
  });
}

for (const width of [360, 1280]) {
  test(`the keyboard saves the cash flow as a spreadsheet at ${width}px`, async ({ page }) => {
    await open(page, "/financeiro/fluxo-de-caixa", width);
    const button = page.getByRole("button", { name: "Baixar em planilha" });
    await button.focus();
    await expectAccessible(page, width);
    const saving = page.waitForEvent("download");
    await page.keyboard.press("Enter");
    const saved = await saving;
    expect(saved.suggestedFilename()).toBe("imobflix-fluxo-de-caixa-de-2026.csv");
    const lines = (await readFile(await saved.path(), "utf8")).split("\r\n");
    expect(lines[0]).toMatch(/^\ufeff"Mês";"Saldo do mês";"Acumulado";"Receitas"/);
    expect(lines[4]).toBe('"Março";-8400,00;-18000,00;10200,00;-13100,00;-2900,00;-2000,00;0,00;0,00;-3500,00');
    await expect(button).toBeFocused();
  });
}

test("the months open with the keyboard on the phone", async ({ page }) => {
  await open(page, "/financeiro/fluxo-de-caixa", 360);
  const july = page.getByRole("button", { name: /^Julho/ });
  await july.focus();
  await page.keyboard.press("Enter");
  await expect(july).toHaveAttribute("aria-expanded", "true");
  await expect(page.getByRole("link", { name: "Ver resumo de julho" })).toBeVisible();
  await page.getByRole("radio", { name: "Só efetivado" }).click();
  await expect(page).toHaveURL(/valores=efetivado/);
  await expect(july).toHaveAttribute("aria-expanded", "true");
  await expect(page.getByText(/^Efetivado:/)).toHaveCount(0);
  await expectAccessible(page, 360);
});

test("on the phone the fixed button of the summary covers neither the focus nor the end of the page", async ({ page }) => {
  await open(page, "/financeiro", 360);
  const add = page.getByRole("link", { name: "Novo lançamento" });
  await expect(page.getByRole("heading", { name: "Dezembro de 2026" })).toBeVisible();
  const fixed = await add.boundingBox();
  const covered = () =>
    page.evaluate((top) => (document.activeElement?.getBoundingClientRect().bottom ?? 0) > top, fixed?.y ?? 0);
  await page.getByRole("button", { name: /^Gastos por categoria/ }).click();
  const others = page.locator("summary", { hasText: "Outras (2)" });
  await others.focus();
  await expect(others).toBeFocused();
  // WebKit scrolls to the focus only in the next frame.
  await expect.poll(covered).toBe(false);
  await page.keyboard.press("Enter");
  await expect(page.getByText("Brindes", { exact: true })).toBeVisible();
  await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
  const last = await page.getByRole("main").evaluate((main) =>
    Math.max(...[...main.querySelectorAll("a, summary, td, li, section")].filter((item) => !item.closest(".max-md\\:fixed")).map((item) => item.getBoundingClientRect().bottom)),
  );
  expect(last).toBeLessThanOrEqual(fixed?.y ?? 0);
  await add.click();
  await expect(page).toHaveURL(/\/financeiro\/lancamentos\?livro=empresa.*novo=1/);
});
