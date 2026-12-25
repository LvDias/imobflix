import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, test } from "./test";

type Schemas = components["schemas"];

const both = (counted: number, settled = counted): Schemas["TotalsDto"] => ({ counted, settled });
const statement = (income: Schemas["TotalsDto"]): Schemas["StatementDto"] => ({
  income,
  expense: both(0),
  result: income,
  investment: both(0),
  redemption: both(0),
  contribution: both(0),
  withdrawal: both(0),
  balance: income,
  accumulated: income,
});
const opening_balance: Schemas["OpeningBalanceDto"] = { year: 2026, source: "zero", amount: both(0), version: null };
const month = statement(both(1_510_000, 1_210_000));
const year = statement(both(9_000_000, 8_100_000));
const summary: Schemas["SummaryDto"] = {
  has_entries: true,
  opening_balance,
  month: { statement: month, categories: [] },
  year: { statement: year, categories: [] },
};
const cashFlow: Schemas["CashFlowDto"] = {
  opening_balance,
  months: Array.from({ length: 12 }, (_, index) => ({ month: index + 1, statement: month })),
  year,
};

const deal: Schemas["DealDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000d1",
  version: 1,
  stage_id: "visita",
  property_title: "Apartamento Exemplo",
  value_cents: 35_000_000,
  fee: null,
  assignees: [],
  labels: [],
  is_link_unavailable: false,
  leads: [],
  missing: { deal: ["fee"], contacts: [] },
  parties: [{ contact_id: "bia", name: "Bia Inventada", role: "buyer", whatsapp: "+5562999990000", is_main: true }],
  is_late: false,
  erasure_request_ids: [],
  possible_duplicate: false,
  created_at: "2026-12-01T15:00:00Z",
  updated_at: "2026-12-01T15:00:00Z",
};
const stages: Schemas["StageDto"][] = [
  { id: "visita", kind: "open", name: "Visita" },
  { id: "fechado", kind: "closed", name: "Fechado" },
];

async function prepare(page: Page, width: number, colorScheme: "light" | "dark" = "light") {
  await page.clock.setFixedTime(new Date("2026-12-22T15:00:00Z"));
  await page.route(/\/api\/finance\/books\/[^/]+\/summary\?/, (route) => route.fulfill({ json: { data: summary } }));
  await page.route(/\/api\/finance\/books\/[^/]+\/cash-flow\?/, (route) => route.fulfill({ json: { data: cashFlow } }));
  await page.route("**/api/finance/starting-categories?*", (route) => route.fulfill({ json: { data: [] } }));
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
}

async function countToReview(page: Page, to_review: number) {
  const reads: string[] = [];
  await page.route("**/api/finance/commissions?*", (route) => {
    reads.push(route.request().url());
    return route.fulfill({
      json: { data: [], meta: { page: 1, per_page: 1, total: 0 }, counts: { to_review, issues: 0 } },
    });
  });
  return reads;
}

async function closeDeal(page: Page, fee: string) {
  let current = deal;
  await page.route(/\/api\/stages$/, (route) => route.fulfill({ json: { data: stages } }));
  await page.route(`**/api/deals/${deal.id}`, (route) => route.fulfill({ json: { data: current } }));
  await page.route(`**/api/deals/${deal.id}/close`, (route) => {
    current = { ...deal, version: 2, stage_id: "fechado", closed_on: "2026-12-22", missing: null };
    return route.fulfill({ json: { data: { id: deal.id, version: 2, stage_id: "fechado" } } });
  });
  await page.goto(`/negocios/${deal.id}`);
  await page.getByRole("button", { name: "Fechar negócio" }).click();
  await page.getByLabel("Honorários em reais").fill(fee);
  await page.getByRole("dialog").getByRole("button", { name: "Fechar negócio" }).click();
}

const received = (page: Page) => page.getByRole("link", { name: /^Recebido em dezembro de 2026, R\$ 12\.100,00 ?, ver lançamentos$/ });
const allPending = (page: Page) => page.getByRole("link", { name: "Ver tudo o que falta receber em 2026 (R$ 9.000,00)" });

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    const at = `${width}px ${colorScheme}`;

    test(`the income of the month and the note have no axe violations at ${at}`, async ({ page }) => {
      await prepare(page, width, colorScheme);
      const reads = await countToReview(page, 2);
      await page.goto("/financeiro");
      await expect(received(page)).toBeVisible();
      await expect(page.getByRole("note")).toContainText("2 comissões a revisar ainda não entram em nenhum livro.");
      await expectAccessible(page, width);
      expect(reads).toHaveLength(1);
    });

    test(`the kinds of book have no axe violations at ${at}`, async ({ page }) => {
      await prepare(page, width, colorScheme);
      await page.goto("/financeiro/ajustes?secao=livros&novo=1");
      const sheet = page.getByRole("dialog", { name: "Criar livro" });
      await expect(sheet.getByText(/^Para o dinheiro do trabalho\./)).toBeVisible();
      await expect(sheet.getByText("Para as contas da casa e da família.")).toBeVisible();
      await expect(sheet.getByRole("radio", { checked: true })).toHaveCount(0);
      await expectAccessible(page, width);
    });

    test(`the notice of a closed deal leads to the commissions at ${at}`, async ({ page }) => {
      await prepare(page, width, colorScheme);
      await closeDeal(page, "9.100");
      await expect(page.getByText(/^Negócio fechado\. A comissão vai para o Financeiro/)).toBeVisible();
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Ver comissões" }).click();
      await expect(page).toHaveURL(/\/financeiro\/comissoes$/);
      await expect(page.getByText(/^Quando um negócio com honorários for fechado/)).toBeVisible();
      await expectAccessible(page, width);
    });
  }

  test(`the skeleton of the income has the height of the card at ${width}px`, async ({ page }) => {
    await prepare(page, width);
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    await page.route(/\/api\/finance\/books\/[^/]+\/summary\?/, async (route) => {
      await held;
      await route.fulfill({ json: { data: summary } });
    });
    await page.goto("/financeiro");
    const card = page.getByRole("main").locator("[data-slot=card]").first();
    await expect(card.locator("[data-slot=skeleton]").first()).toBeVisible();
    const loading = await card.boundingBox();
    release();
    await expect(received(page)).toBeVisible();
    const loaded = await card.boundingBox();
    expect(Math.abs((loaded?.height ?? 0) - (loading?.height ?? 0))).toBeLessThanOrEqual(1);
  });
}

test("on the phone the label is above the amount and the link of the year has 44px", async ({ page }) => {
  await prepare(page, 360);
  await page.goto("/financeiro");
  const label = await page.getByText("Recebido em dezembro de 2026", { exact: true }).boundingBox();
  const amount = await received(page).boundingBox();
  expect(amount?.y).toBeGreaterThanOrEqual((label?.y ?? 0) + (label?.height ?? 0));
  expect((await allPending(page).boundingBox())?.height).toBeGreaterThanOrEqual(44);
});

test("from 768px the label and the amount are side by side", async ({ page }) => {
  await prepare(page, 768);
  await page.goto("/financeiro");
  const label = await page.getByText("Recebido em dezembro de 2026", { exact: true }).boundingBox();
  const amount = await received(page).boundingBox();
  expect(amount?.x).toBeGreaterThanOrEqual((label?.x ?? 0) + (label?.width ?? 0));
  expect(amount?.y).toBeLessThan((label?.y ?? 0) + (label?.height ?? 0));
});

test("the amounts lead to the income entries with the filters filled in", async ({ page }) => {
  await prepare(page, 1280);
  await page.route(/\/api\/finance\/books\/[^/]+\/(entries|catalog)/, (route) =>
    route.fulfill({
      json: route.request().url().includes("catalog")
        ? { data: { accounts: [], cards: [], categories: [], subcategories: [] } }
        : { data: [], meta: { page: 1, per_page: 20, total: 0 }, totals: {} },
    }),
  );
  await page.goto("/financeiro");
  await allPending(page).click();
  await expect(page).toHaveURL(/\/financeiro\/lancamentos\?livro=empresa&ano=2026&mes=todos&grupo=receita&situacao=aguardando$/);
});

test("a deal closed without a fee says nothing about commissions", async ({ page }) => {
  await prepare(page, 1280);
  await closeDeal(page, "0");
  await expect(page.getByText("Negócio fechado.", { exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: "Ver comissões" })).toHaveCount(0);
});
