import type { Page } from "@playwright/test";
import { brandName } from "../lib/brand";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { staysTyped, type Typed } from "./left-page";
import { expect, test } from "./test";

type Schemas = components["schemas"];

const debtsPath = "/financeiro/dividas";
const netWorthPath = "/financeiro/patrimonio";
const largest = 99_999_999_999;
const longName = "Cartão de crédito antigo com um nome bastante comprido mesmo";

const debt = (id: string, name: string, changes: Partial<Schemas["CardDebtDto"]> = {}): Schemas["CardDebtDto"] => ({
  id,
  version: 1,
  name,
  balance: 400_000,
  monthly_rate: "12.5",
  monthly_payment: 60_000,
  card: null,
  ...changes,
});

const loan = (id: string, name: string, changes: Partial<Schemas["LoanDto"]> = {}): Schemas["LoanDto"] => ({
  id,
  version: 1,
  name,
  installment: 120_000,
  total_installments: 48,
  paid_installments: 12,
  remaining_installments: 36,
  next_due_on: "2027-01-10",
  due_day: 10,
  outstanding: 3_600_000,
  monthly_rate: "1.2",
  ...changes,
});

const plan: Schemas["PayoffPlanDto"] = {
  debts: [
    { id: "longa", payoff: { months: 600, year: 2076, month: 12, interest: largest * 600 } },
    { id: "azul", payoff: { months: 11, year: 2027, month: 11, interest: 210_000 } },
    { id: "verde", payoff: null },
  ],
  total: null,
};

const filled: Record<string, unknown> = {
  "card-debts": {
    data: [
      debt("longa", longName, { balance: largest, monthly_rate: "99.9999", monthly_payment: largest }),
      debt("azul", "Cartão Azul"),
      debt("verde", "Cartão Verde", { monthly_rate: "9.9" }),
    ],
    plan,
    total: largest + 800_000,
  } satisfies Schemas["CardDebtListResponse"],
  "payoff-simulation": {
    data: {
      without_extra: { ...plan, total: { months: 26, year: 2029, month: 2, interest: 390_000 } },
      with_extra: { ...plan, total: { months: 14, year: 2028, month: 2, interest: 207_000 } },
      saving: { months: 12, interest: 183_000 },
    },
  } satisfies Schemas["PayoffSimulationResponse"],
  loans: {
    data: [
      loan("carro", "Carro"),
      loan("sala", `Financiamento ${longName}`.slice(0, 60), {
        installment: largest,
        outstanding: largest * 600,
        total_installments: 600,
        paid_installments: 0,
        remaining_installments: 600,
        monthly_rate: null,
      }),
      loan("moto", "Moto", { paid_installments: 48, remaining_installments: 0, outstanding: 0 }),
    ],
    total: largest * 600 + 3_600_000,
  } satisfies Schemas["LoanListResponse"],
  "loans/carro/payments": {
    data: [
      { id: "p12", number: 12, entry_id: "e12", date: "2026-12-10", amount: 120_000 },
      { id: "p11", number: 11, entry_id: "e11", date: "2026-11-10", amount: 120_000 },
    ],
  } satisfies Schemas["LoanPaymentsResponse"],
  assets: {
    data: [
      { id: "sala", version: 1, name: longName, kind: "equipment", value: largest, valued_on: "2026-12-10" },
      { id: "carro", version: 1, name: "Carro", kind: "vehicle", value: 5_000_000, valued_on: "2026-12-10" },
    ],
    total: largest + 5_000_000,
  } satisfies Schemas["AssetListResponse"],
  "net-worth": {
    data: {
      assets: largest,
      investments: largest,
      card_debts: largest,
      loans: largest * 600,
      net_worth: -largest * 599,
    },
  } satisfies Schemas["NetWorthResponse"],
  catalog: {
    data: {
      accounts: [],
      cards: [{ id: "cartao", name: "Cartão Azul", limit: 500_000, closing_day: 5, due_day: 12, version: 1 }],
      categories: [{ id: "amortizacao", name: "Amortização", group: "expense", version: 1 }],
      subcategories: [],
      ids_with_entries: [],
    },
  } satisfies { data: Schemas["CatalogDto"] },
};

const empty: Record<string, unknown> = {
  ...filled,
  "card-debts": { data: [], plan: { debts: [], total: null }, total: 0 },
  loans: { data: [], total: 0 },
  assets: { data: [], total: 0 },
  "net-worth": { data: { assets: 0, investments: 0, card_debts: 0, loans: 0, net_worth: 0 } },
};

async function open(
  page: Page,
  address: string,
  width: number,
  colorScheme: "light" | "dark" = "light",
  answers = filled,
) {
  await page.clock.setFixedTime(new Date("2026-12-22T15:00:00Z"));
  await page.route("**/api/finance/books/empresa/**", (route) => {
    const request = route.request();
    const resource = new URL(request.url()).pathname.split("/books/empresa/")[1];
    if (request.method() === "POST") {
      const paid = loan("carro", "Carro", { paid_installments: 13, remaining_installments: 35 });
      return route.fulfill({ status: 201, json: { data: paid } });
    }
    return route.fulfill(resource in answers ? { json: answers[resource] } : { status: 403, json: {} });
  });
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(address);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
}

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });

async function close(page: Page, trigger: string) {
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(button(page, trigger)).toBeFocused();
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    const at = `${width}px ${colorScheme}`;

    test(`the debts have no axe violations at ${at}`, async ({ page }) => {
      await open(page, debtsPath, width, colorScheme);
      await expect(page).toHaveTitle(`Dívidas · Financeiro · ${brandName}`);
      await expect(page.getByText("Uma das dívidas não quita com o pagamento atual.")).toBeVisible();
      await page.getByText("Quitados (1)").click();
      await expect(button(page, "Moto")).toBeVisible();
      await expectAccessible(page, width);
      await page.getByLabel(/^Pagamento extra/).fill("300");
      await button(page, "Simular").click();
      await expect(page.getByText(/economiza R\$ 1\.830,00 em juros\.$/)).toBeVisible();
      await expect(page).toHaveURL(/extra=30000/);
      await expectAccessible(page, width);
    });

    test(`the sheets of a debt and a loan have no axe violations at ${at}`, async ({ page }) => {
      await open(page, debtsPath, width, colorScheme);
      await button(page, "Nova dívida").click();
      const sheet = page.getByRole("dialog", { name: "Nova dívida" });
      await sheet.getByLabel("Nome da dívida").press("Enter");
      await expect(sheet.getByText("Preencha este campo.").first()).toBeVisible();
      await expectAccessible(page, width);
      await close(page, "Nova dívida");

      await button(page, "Carro").click();
      await expect(button(page, "Desfazer última parcela")).toBeVisible();
      await expectAccessible(page, width);
      await button(page, "Excluir empréstimo").click();
      await expect(page.getByRole("alertdialog", { name: "Excluir o empréstimo?" })).toBeVisible();
      await expectAccessible(page, width);
      await page.getByRole("alertdialog").getByRole("button", { name: "Cancelar" }).click();
      await expect(button(page, "Excluir empréstimo")).toBeFocused();
      await close(page, "Carro");

      await button(page, "Registrar parcela paga de Carro").click();
      await expect(page.getByText("Parcela 13 de 48")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`the net worth has no axe violations at ${at}`, async ({ page }) => {
      await open(page, netWorthPath, width, colorScheme);
      await expect(page).toHaveTitle(`Patrimônio · Financeiro · ${brandName}`);
      await expect(page.getByText("Suas dívidas são maiores que seus bens e investimentos.")).toBeVisible();
      await expect(button(page, "Carro")).toBeVisible();
      await expectAccessible(page, width);
      await button(page, "Carro").click();
      await expect(page.getByLabel("Valor estimado em reais")).toHaveValue("50.000,00");
      await expectAccessible(page, width);
    });

    test(`the empty and failed pages have no axe violations at ${at}`, async ({ page }) => {
      await open(page, debtsPath, width, colorScheme, empty);
      await expect(page.getByText("Nenhuma dívida de cartão.")).toBeVisible();
      await expect(page.getByText("Nenhum empréstimo.")).toBeVisible();
      await expectAccessible(page, width);
      await page.unrouteAll();
      await open(page, netWorthPath, width, colorScheme, empty);
      await expect(page.getByText("Nenhum bem cadastrado")).toBeVisible();
      await expectAccessible(page, width);
      await page.unrouteAll();
      await open(page, debtsPath, width, colorScheme, {});
      await expect(page.getByText("Não foi possível carregar os empréstimos.")).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

for (const width of [360, 768, 1024, 1280]) {
  test(`the largest amounts fit with room to spare at ${width}px`, async ({ page }) => {
    for (const path of [debtsPath, netWorthPath]) {
      await page.unrouteAll();
      await open(page, path, width);
      await expect(page.getByRole("button", { name: longName })).toBeVisible();
      await expect(page.getByRole("table")).toHaveCount(width === 1280 || (path === netWorthPath && width >= 768) ? 1 : 0);
      await page.addStyleTag({ content: "main * { letter-spacing: 0.03em !important; }" });
      const cut = await page
        .locator("main :is(td, th, li, dl, dl > div, section, p, [data-slot=table-container])")
        .evaluateAll((elements) =>
          elements.filter(({ scrollWidth, clientWidth }) => scrollWidth > clientWidth).map(({ textContent }) => textContent),
        );
      expect(cut).toEqual([]);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
    }
  });
}

test("an installment is recorded by keyboard and the focus goes back", async ({ page }) => {
  await open(page, debtsPath, 360);
  const pay = button(page, "Registrar parcela paga de Carro");
  await pay.focus();
  await page.keyboard.press("Enter");
  await page.getByLabel("Valor pago em reais").press("Enter");
  await expect(page.getByText("Parcela registrada. Faltam 35.")).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(pay).toBeFocused();
});

test("the last installment undone with the page left behind: another page stays, and the sheet closes on the way back", async ({ page }) => {
  await open(page, debtsPath, 1280);
  const answer = Promise.withResolvers<void>();
  const undone: string[] = [];
  await page.route("**/api/finance/books/empresa/loans/carro/payments/*", async (route) => {
    undone.push(route.request().method());
    await answer.promise;
    return route.fulfill({ json: { data: loan("carro", "Carro") } });
  });
  await button(page, "Carro").click();
  await button(page, "Desfazer última parcela").click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Desfazer parcela" }).click();
  await expect.poll(() => undone).toEqual(["DELETE"]);
  await page.evaluate(() =>
    (window as unknown as { next: { router: { push: (to: string) => void } } }).next.router.push("/configuracoes/perfil"),
  );
  await expect(page).toHaveURL(/perfil$/);
  answer.resolve();
  await expect(page.getByText("Parcela desfeita.")).toHaveCount(1);
  await expect(page).toHaveURL(/perfil$/);
  await page.goBack();
  await expect(page).toHaveURL(/dividas/);
  await expect(button(page, "Registrar parcela paga de Carro")).toBeVisible();
  await expect(page.getByRole("dialog").filter({ visible: true })).toHaveCount(0);
  expect(undone).toHaveLength(1);
});

const kept: Typed[] = [
  { start: "/financeiro/dividas", press: ["Nova dívida"], field: "Nome da dívida", text: "Texto digitado" },
  { start: "/financeiro/dividas", press: ["Novo empréstimo"], field: "Nome", text: "Texto digitado" },
  { start: "/financeiro/dividas", press: ["Carro"], field: "Nome", text: "Texto digitado" },
  { start: "/financeiro/dividas", press: ["Registrar parcela paga de Carro"], field: "Valor pago em reais", text: "123,00" },
  { start: "/financeiro/patrimonio", press: ["Novo bem"], field: "Nome do bem", text: "Texto digitado" },
];
for (const typed of kept) {
  const { start, press, field } = typed;
  test(`what was typed is there after 6 minutes on another page: ${[start, ...press, field].join(" ")}`, async ({ page }) => {
    await page.clock.install();
    await open(page, start, 1280);
    await staysTyped(page, typed);
  });
}
