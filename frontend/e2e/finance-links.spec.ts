import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];

const marketing = "0193e0a0-0000-7000-8000-000000000101";
const found = "0193e0a0-0000-7000-8000-000000000102";
const amounts = { counted: 100_000, settled: 80_000 };
const statement = Object.fromEntries(
  ["income", "expense", "investment", "redemption", "contribution", "withdrawal", "result", "balance", "accumulated"].map(
    (part) => [part, amounts],
  ),
) as unknown as Schemas["StatementDto"];
const spending = { category_id: marketing, name: "Marketing", ...amounts, is_category_removed: false };

const charge: Schemas["ChargeDto"] = {
  id: "aluguel",
  book_id: "empresa",
  version: 1,
  name: "Aluguel",
  payment_method: "pix",
  amount: 15_000,
  frequency: "monthly",
  due_day: 10,
  notice_day: 5,
  category: { id: marketing, name: "Marketing" },
  responsible: null,
  is_active: true,
  notify: true,
  status: "up_to_date",
  late_count: 0,
  late_total: 0,
  paid_until: "2026-12-10",
  next_due_date: "2027-01-10",
  next_notice_date: "2027-01-05",
  external_reference: null,
};

const loan: Schemas["LoanDto"] = {
  id: "carro",
  version: 1,
  name: "Carro",
  installment: 120_000,
  total_installments: 48,
  paid_installments: 12,
  remaining_installments: 36,
  next_due_on: "2027-01-10",
  due_day: 10,
  outstanding: 3_600_000,
  monthly_rate: "1.2",
};

const entry: Schemas["EntryDto"] = {
  id: found,
  version: 1,
  date: "2026-09-09",
  description: "Lançamento achado",
  group: "expense",
  category: { id: marketing, name: "Marketing" },
  payment_method: "pix",
  amount: 15_000,
  status: "settled",
  frequency: "once",
  origin: "manual",
  is_linked: false,
  has_hidden_side: false,
};

const nothing = { charges: 0, amount: 0 };

const answers: Record<string, unknown> = {
  [`entries/${found}`]: { data: entry },
  summary: {
    data: {
      has_entries: true,
      opening_balance: { year: 2026, source: "carried", amount: amounts, version: null },
      month: { statement, categories: [{ category_id: marketing, name: "Marketing", group: "expense", totals: amounts }] },
      year: { statement, categories: [] },
    } satisfies Schemas["SummaryDto"],
  },
  "cash-flow": {
    data: {
      opening_balance: { year: 2026, source: "carried", amount: amounts, version: null },
      months: Array.from({ length: 12 }, (_, index) => ({ month: index + 1, statement })),
      year: statement,
    } satisfies Schemas["CashFlowDto"],
  },
  budgets: {
    data: {
      amount: 200_000,
      counted: 100_000,
      budgets: [
        {
          budget: { id: "meta", category_id: marketing, version: 1 },
          spending,
          amount: 200_000,
          remaining: 100_000,
          percentage: "50.0",
          status: "within_limit",
        },
      ],
      without_budget: [],
    },
  },
  reserve: { data: { months: 6, saved: 0, version: 1, target: null } } satisfies Schemas["ReserveResponse"],
  charges: {
    data: [charge],
    totals: { late: nothing, late_deactivated: nothing },
    responsibles: [],
  } satisfies Schemas["ChargeListResponse"],
  "charges/aluguel": {
    data: charge,
    payments: [
      { id: "p1", due_date: "2026-09-10", date: "2026-09-09", amount: 15_000, entry_id: found, entry_status: "settled" },
    ],
  },
  "card-debts": { data: [], plan: { debts: [], total: null }, total: 0 } satisfies Schemas["CardDebtListResponse"],
  loans: { data: [loan], total: 3_600_000 } satisfies Schemas["LoanListResponse"],
  "loans/carro/payments": {
    data: [{ id: "p12", number: 12, entry_id: found, date: "2026-11-10", amount: 120_000 }],
  } satisfies Schemas["LoanPaymentsResponse"],
  assets: { data: [], total: 0 } satisfies Schemas["AssetListResponse"],
  "net-worth": {
    data: { assets: 0, investments: 500_000, card_debts: 0, loans: 0, net_worth: 500_000 },
  } satisfies Schemas["NetWorthResponse"],
  catalog: {
    data: {
      accounts: [],
      cards: [],
      categories: [{ id: marketing, name: "Marketing", group: "expense", version: 1 }],
      subcategories: [],
      ids_with_entries: [],
    } satisfies Schemas["CatalogDto"],
  },
};

const commissions: Schemas["CommissionListResponse"] = {
  data: [
    {
      id: marketing,
      version: 1,
      status: "confirmed",
      deal: { id: marketing, property_title: "Casa Exemplo", buyer_name: null, can_open: true },
      closed_on: "2026-12-20",
      sale_value: 35_000_000,
      fee: 910_000,
      fee_percentage: "2.6000",
      amount: 910_000,
      book: { id: "empresa", name: "Empresa Exemplo" },
      entries: { settled_count: 0, pending_count: 3, received: 0, pending: 910_000 },
      has_other_issue: false,
    },
  ],
  meta: { page: 1, per_page: 20, total: 1 },
  counts: { to_review: 0, issues: 0 },
};

const rentalFees: Schemas["RentalFeeListResponse"] = {
  data: [
    {
      id: marketing,
      status: "confirmed",
      kind: "administration",
      property_code: "IM-0042",
      month: "2026-08",
      happened_on: "2026-09-09",
      amount: 25_000,
      confirmed_amount: 25_000,
      book: { id: "empresa", name: "Empresa Exemplo" },
      entry_on: "2026-09-09",
      reviewed_on: "2026-09-10",
    },
  ],
  meta: { page: 1, per_page: 20, total: 1 },
  counts: { to_review: 0, issues: 0 },
};

const open = (page: Page, name: string) => page.getByRole("button", { name, exact: true }).click();

const links: {
  from: string;
  address: string;
  link: string | RegExp;
  before?: (page: Page) => Promise<void>;
  // The closed row that has the link. The person finds it open on the way back.
  row?: RegExp;
  // Without it, the link asks for the one entry, by its id.
  asked?: Record<string, string>;
}[] = [
  {
    from: "a total of Resumo",
    address: "/financeiro?livro=empresa&ano=2026&mes=9",
    row: /^Setembro de 2026/,
    link: /^Gastos, total/,
    asked: { year: "2026", month: "9", group: "expense", status: "counted" },
  },
  {
    from: "the result of Resumo",
    address: "/financeiro?livro=empresa&ano=2026&mes=9",
    row: /^Setembro de 2026/,
    link: /^Resultado, efetivado/,
    asked: { year: "2026", month: "9", group: "income,expense", status: "settled" },
  },
  {
    from: "a category of Resumo",
    address: "/financeiro?livro=empresa&ano=2026&mes=9",
    row: /^Gastos por categoria/,
    link: /^Marketing, total/,
    asked: { year: "2026", month: "9", category: marketing, status: "counted" },
  },
  {
    from: "a goal of Metas",
    address: "/financeiro/metas?livro=empresa&ano=2026&mes=9",
    link: /^Marketing ?, ver lançamentos$/,
    asked: { year: "2026", month: "9", category: marketing, status: "counted" },
  },
  {
    from: "a payment of Cobranças",
    address: "/financeiro/avisos?livro=empresa",
    before: (page) => open(page, "Aluguel"),
    link: /^Ver lançamento/,
  },
  {
    from: "an installment of Dívidas",
    address: "/financeiro/dividas?livro=empresa",
    before: (page) => open(page, "Carro"),
    link: /^Ver lançamento/,
  },
  {
    from: "the investments of Patrimônio",
    address: "/financeiro/patrimonio?livro=empresa&ano=2026",
    link: /^Ver os de 2026/,
    asked: { year: "2026", group: "investment,redemption", status: "settled" },
  },
  {
    from: "a commission of Comissões",
    address: "/financeiro/comissoes?ver=confirmadas&livro=pessoal&ano=2026&mes=9",
    link: "Ver lançamentos de Casa Exemplo",
    asked: { commission: marketing },
  },
  {
    from: "a fee of Taxas de aluguel",
    address: "/financeiro/taxas-de-aluguel?ver=confirmadas&livro=pessoal&ano=2026&mes=12",
    link: /^Ver lançamentos: Taxa de administração, IM-0042/,
    asked: { year: "2026", month: "9" },
  },
];

for (const { from, address, link, before, row, asked } of links) {
  test(`${from} opens the filtered list`, async ({ page }) => {
    const searches: Record<string, string>[] = [];
    await page.clock.setFixedTime(new Date("2026-12-22T15:00:00Z"));
    await page.route("**/api/finance/books/empresa/**", (route) => {
      const url = new URL(route.request().url());
      const resource = url.pathname.split("/books/empresa/")[1];
      if (resource !== "entries") {
        return route.fulfill(resource in answers ? { json: answers[resource] } : { status: 403, json: {} });
      }
      searches.push(Object.fromEntries(url.searchParams));
      const totals = { income: 0, expense: 15_000, investment: 0, redemption: 0, contribution: 0, withdrawal: 0 };
      return route.fulfill({ json: { data: [entry], meta: { page: 1, per_page: 20, total: 1 }, totals } });
    });
    await page.route("**/api/finance/commissions?*", (route) => route.fulfill({ json: commissions }));
    await page.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, rental_fees_enabled: true } } }));
    await page.route("**/api/finance/rental-fees?*", (route) => route.fulfill({ json: rentalFees }));
    await page.goto(address);
    await before?.(page);
    const closed = row && page.getByRole("button", { name: row });
    await closed?.click();
    await page.getByRole("link", { name: link }).first().click();
    await expect(page.getByRole("heading", { level: 1, name: "Lançamentos" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Lançamento achado", exact: true })).toBeVisible();
    expect(searches).toEqual(asked ? [{ ...asked, page: "1", per_page: "20" }] : []);
    if (!closed) return;
    await page.goBack();
    await expect(page.getByRole("heading", { level: 1, name: "Resumo" })).toBeVisible();
    await expect(closed).toHaveAttribute("aria-expanded", "true");
    await expect(page.getByRole("link", { name: link }).first()).toBeVisible();
  });
}
