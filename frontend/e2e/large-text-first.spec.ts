import type { Locator, Page } from "@playwright/test";
import { businessDate } from "../components/shared/business-date";
import { savedProfile } from "../features/profile/components/test-support";
import type { components } from "../lib/api/schema";
import { legalVersions } from "../lib/legal";
import { expectAccessible } from "./axe";
import { dealCounts } from "./deal-counts";
import { expectInReach, expectNothingLost, largeText } from "./large-text";
import { expectInPlace, expectWholeMenu, middleSizes } from "./middle-sizes";
import { asAgency, expect, owner, test } from "./test";
import { openAll } from "./record-rows";
import { openSecurityRow, openSecurityRows } from "./security-rows";

type Schemas = components["schemas"];

const id = (number: number) => `0193e0a0-0000-7000-8000-${String(number).padStart(12, "0")}`;
const most = 99_999_999_999;
const longName = "Bia Inventada de Sobrenome Bastante Comprido Para Caber";
const longText = "Lançamento com uma descrição bastante comprida, como as que vêm no extrato do banco";
const title = "Apartamento Exemplo no Residencial Inventado das Palmeiras, torre 2";
const occurred_at = "2026-12-01T15:00:00Z";
const ana = { id: id(1), name: "Ana Exemplo" };
const caio = { id: id(2), name: "Caio Exemplo de Nome Bastante Comprido" };

const label = { id: id(10), name: "Minha Casa Minha Vida", color: "blue" } as const;
const stages: Schemas["StageDto"][] = [
  { id: id(20), kind: "new", name: "Novo" },
  { id: id(21), kind: "open", name: "Etapa com nome comprido de 40 caracteres" },
  { id: id(22), kind: "documentation", name: "Documentação" },
  { id: id(23), kind: "closed", name: "Fechado" },
  { id: id(24), kind: "lost", name: "Perdido" },
];

const contact: Schemas["ContactDto"] = {
  id: id(30),
  version: 1,
  contact_type: "person",
  name: longName,
  whatsapp: "+5562999990000",
  email: "bia.inventada.com.endereco.comprido@exemplo.com",
  document: { type: "cpf", ending: "25" },
  rg: { ending: "67" },
  rg_issuer: "SSP-GO",
  birth_date: "1985-03-12",
  age: 41,
  marital_status: "married",
  profession: "Arquiteta",
  zip_code: "74000000",
  street: "Rua Exemplo",
  number: "10",
  district: "Centro",
  city: "Goiânia",
  state: "GO",
  profiles: ["buyer", "investor"],
  labels: [label],
  source: "agency_list",
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
  notes: "Gosta de varanda.",
};
const party = (contact_id: string, name: string, role: Schemas["PartyRoleDto"]) => ({
  contact_id,
  name,
  role,
  is_main: role === "buyer",
  whatsapp: "+5562999990000",
});
const deal: Schemas["DealDto"] = {
  id: id(40),
  version: 1,
  stage_id: id(22),
  property_title: title,
  development: "Residencial Inventado",
  floor_plan: "Planta 3 quartos",
  property_use: "residential",
  property_type: "Apartamento",
  value_cents: most,
  fee: { typed: "percentage", percentage: "2.6000", amount_cents: 910_000 },
  contract_url: "https://exemplo.com/contrato",
  description: "Prefere andar alto.\nTem um cachorro.",
  due_on: "2026-12-01",
  assignees: [ana],
  labels: [label],
  erasure_request_ids: [],
  leads: [],
  is_link_unavailable: false,
  missing: { deal: ["property_title"], contacts: [{ contact_id: id(30), name: longName, fields: ["document", "rg", "address"] }] },
  parties: [party(id(30), longName, "buyer"), party(id(31), "Caio Teste", "seller")],
  is_late: true,
  stopped_days: 9,
  created_at: occurred_at,
  possible_duplicate: false,
  updated_at: occurred_at,
};
const card = (number: number, stage_id: string, more: Partial<Schemas["DealCardDto"]> = {}): Schemas["DealCardDto"] => ({
  id: id(number),
  version: 1,
  stage_id,
  customer: { contact_id: id(30), name: longName },
  property_title: title,
  value_cents: most,
  labels: [label],
  assignees: [ana, caio],
  checklist: { done: 3, total: 7 },
  next_action: { id: id(50), action: "Ligar para confirmar a visita de sábado", due_on: businessDate(-1), due_time: "14:30" },
  due_on: businessDate(-1),
  is_late: true,
  has_removed_floor_plan: false,
  possible_duplicate: true,
  stopped_days: 9,
  updated_at: occurred_at,
  ...more,
});
const cards = [card(41, id(20)), card(42, id(20), { is_late: false, labels: [], value_cents: null }), card(43, id(21))];

const followUp = (number: number, action: string, days: number): Schemas["FollowUpDto"] => ({
  id: id(number),
  action,
  due_on: businessDate(days),
  due_time: "14:30",
  contact: { id: id(30), name: longName },
  deal: { id: id(40), property_title: title },
  assignee: number % 2 ? caio : ana,
});
const followUps = [
  followUp(50, "Ligar para confirmar a visita de sábado", -1),
  followUp(51, "Enviar a proposta", 0),
  followUp(52, "Levar as chaves", 2),
];
const birthdays: Schemas["BirthdayDto"][] = [0, 1].map((days) => ({
  id: id(55 + days),
  name: longName,
  whatsapp: "+5562999990000",
  birth_date: "1984-02-29",
  birthday_on: businessDate(days),
  turns: 42,
}));
const file = {
  id: id(57),
  kind: "contract",
  file_name: "contrato-de-compra-e-venda-assinado.pdf",
  content_type: "application/pdf",
  size_bytes: 1_572_864,
  created_at: occurred_at,
  contact_id: id(30),
  deal_id: id(40),
};
const siteForm: Schemas["ListedLeadFormDto"] = {
  id: id(60),
  version: 1,
  key: id(61),
  name: "Página inicial do site com um nome bem comprido",
  intent: "buy",
  sites: ["https://www.sitedeexemplo.com.br"],
  is_active: true,
  consent_text: "Autorizo o uso destes dados para falar comigo.",
  consent_version: 4,
  notice: "Com o envio, também fica guardado o endereço desta página.",
  is_notice_current: true,
  policy_url: "https://www.sitedeexemplo.com.br/privacidade",
  policy_name: "Ana Imóveis",
  has_old_code: false,
};
const members: Schemas["MemberDto"][] = [
  { ...ana, email: owner.email, role: "owner", finance_granted: false, is_current_user: true },
  { ...caio, email: `${"endereco.muito.longo.".repeat(3)}@exemplo.com`, role: "broker", finance_granted: true, is_current_user: false },
];
const invitations: Schemas["InvitationDto"][] = [
  { id: id(62), email: "davi@exemplo.com", kind: "member", role: "finance", expires_at: "2026-12-01T15:00:00Z", is_expired: true },
];

const category = { id: id(70), name: "Marketing e anúncios em portais de imóveis de todo o estado" };
const account = { id: id(71), name: "Banco com um nome bastante comprido para caber" };
const catalog: Schemas["CatalogDto"] = {
  accounts: [{ ...account, bank: "Banco Inventado", last_digits: "0042", version: 1 }],
  cards: [{ id: id(72), name: "Cartão Azul", limit: 800_000, closing_day: 5, due_day: 12, version: 1 }],
  categories: [
    { ...category, group: "expense", version: 1 },
    { id: id(73), name: "Vendas diretas", group: "income", version: 1 },
  ],
  subcategories: [{ id: id(74), name: "Anúncios em portais", category: category.id, version: 1 }],
  ids_with_entries: [],
};
const entry = (number: number, more: Partial<Schemas["EntryDto"]> = {}): Schemas["EntryDto"] => ({
  id: id(number),
  version: 1,
  date: "2026-12-10",
  description: longText,
  group: "expense",
  category,
  payment_method: "pix",
  amount: most,
  status: "pending",
  frequency: "once",
  origin: "manual",
  is_linked: false,
  has_hidden_side: false,
  ...more,
});
const entries = [
  entry(80, { installment: { number: 2, count: 12 }, account }),
  entry(81, { status: "settled", group: "income", category: { id: id(73), name: "Vendas diretas" } }),
  entry(82, { status: "cancelled" }),
];
const both = { counted: most, settled: most - 1 };
const statement: Schemas["StatementDto"] = {
  income: both,
  expense: both,
  result: both,
  investment: both,
  redemption: both,
  contribution: both,
  withdrawal: both,
  balance: both,
  accumulated: { counted: -most, settled: -most },
};
const opening_balance: Schemas["OpeningBalanceDto"] = { year: 2026, source: "carried", amount: both, version: null };
const categoryTotals: Schemas["CategoryTotalDto"][] = [{ category_id: category.id, name: category.name, group: "expense", totals: both }];
const invoice: Schemas["InvoiceSummaryDto"] = {
  closing_on: "2026-01-05",
  due_on: "2026-01-12",
  status: "late",
  total: most,
  pending: most,
  pending_count: 2,
  settled: 0,
};
const charge: Schemas["ChargeDto"] = {
  id: id(90),
  book_id: "empresa",
  version: 1,
  name: "Mensalidade do sistema de gestão com um nome bastante comprido",
  payment_method: "pix",
  amount: most,
  frequency: "monthly",
  due_day: 10,
  notice_day: 5,
  category,
  responsible: ana,
  is_active: true,
  notify: true,
  status: "late",
  late_count: 3,
  late_total: most,
  paid_until: "2026-09-10",
  next_due_date: "2026-10-10",
  next_notice_date: "2027-01-05",
  external_reference: null,
};
const commission: Schemas["CommissionDto"] = {
  id: id(91),
  version: 1,
  status: "to_review",
  deal: { id: id(40), property_title: title, buyer_name: longName, can_open: true },
  closed_on: "2026-12-20",
  sale_value: most,
  fee: most,
  fee_percentage: "2.5714",
  entries: { settled_count: 1, pending_count: 2, received: most, pending: most },
  has_other_issue: true,
};
const payoff = { months: 600, year: 2076, month: 12, interest: most * 600 };
const pairSum = { total: most * 9, paired: most, unpaired: most * 8 };

const listed = (data: unknown[], more = {}) => ({ data, meta: { page: 1, per_page: 20, total: data.length }, ...more });

// By the address after /api/, without the search.
const answers: [RegExp, unknown][] = [
  [/^(contacts|contacts\/searches)$/, listed([contact, { ...contact, id: id(31), name: "Caio Teste", labels: [], email: null }])],
  [/^contacts\/birthdays$/, listed(birthdays)],
  [/^contacts\/[^/]+$/, { data: contact }],
  [/^contacts\/[^/]+\/arrival$/, { data: null }],
  [/^contacts\/[^/]+\/(timeline|consents)$/, listed([])],
  [/^deals$/, listed(cards, { counts: dealCounts(cards) })],
  [/^deals\/board$/, { data: stages.map((stage) => ({ stage, total: 1, deals: cards.filter(({ stage_id }) => stage_id === stage.id) })) }],
  [/^deals\/[^/]+$/, { data: deal }],
  [
    /^deals\/[^/]+\/timeline$/,
    listed([{ id: id(58), type: "history", author: caio.name, occurred_at, deal: null, change: { kind: "stage_changed", from: "Novo", to: "Documentação" } }]),
  ],
  [
    /^deals\/[^/]+\/checklist$/,
    { data: ["Matrícula", "Certidão negativa de débitos municipais"].map((text, index) => ({ id: id(59 + index), text, done: index === 0, version: 1 })) },
  ],
  [/^contact-documents$/, { data: [file] }],
  [/^follow-ups$/, listed(followUps)],
  [/^stages$/, { data: stages }],
  [/^labels$/, { data: [{ ...label, contacts: 3, deals: 1 }] }],
  [/^lead-forms$/, listed([siteForm])],
  [/^members$/, listed(members)],
  [/^invitations$/, listed(invitations)],
  [/^profile$/, { data: savedProfile }],
  [/^subscription$/, {
    data: {
      status: "active",
      plan: { name: "Plano Exemplo", published_properties_limit: null, received_leads_limit: null },
      usage: { period: "2026-12", published_properties: 0, received_leads: 0 },
    } satisfies Schemas["SubscriptionDto"],
  }],
  [
    /^audit-records$/,
    listed([
      { id: id(63), actor_id: ana.id, channel: "web", action: "updated", entity: "contact", entity_id: id(30), changes: { name: [null, longName] }, occurred_at },
    ]),
  ],
  [
    /^sessions$/,
    listed([
      { id: id(64), device: "Chrome no Windows", mobile: false, current: true, last_used_at: occurred_at },
      { id: id(65), device: "Safari no iPhone", mobile: true, current: false, last_used_at: occurred_at },
    ]),
  ],
  [/^two-factor$/, { data: { enabled: false, recovery_codes_left: 0 } }],
  [/^marketing-consent$/, { data: { granted: false } }],
  [/^departures$/, listed([])],
  [/^me\/data-copy$/, { data: { available_at: null } }],
  [/^me\/security-events$/, listed([{ id: id(66), event: "bank_details_changed", channel: "web", occurred_at, is_current_session: true }])],
  [/^finance\/starting-categories$/, { data: [] }],
  [/^finance\/members$/, { data: [caio] }],
  [/^finance\/charge-notices$/, {
    data: [{ book: { id: "empresa", name: "Empresa Exemplo" }, charge }],
    meta: { page: 1, per_page: 5, total: 7 },
    books: [{ book: { id: "empresa", name: "Empresa Exemplo" }, count: 7 }],
  } satisfies Schemas["ChargeNoticeListResponse"]],
  [/^finance\/commissions$/, { ...listed([commission]), counts: { to_review: 2, issues: 2 } }],
  [/^finance\/reconciliation$/, {
    data: [{ entry: entry(83, { group: "withdrawal" }), suggestions: [entry(84, { group: "income" })] }],
    meta: { page: 1, per_page: 20, total: 1 },
    totals: { withdrawal: pairSum, contribution: pairSum, paired_count: 2, unpaired_count: 1 },
  } satisfies Schemas["ReconciliationResponse"]],
  [/\/catalog$/, { data: catalog }],
  [/\/opening-balances$/, { data: [opening_balance, { ...opening_balance, year: 2025, source: "typed", version: 6 }] }],
  [/\/summary$/, {
    data: {
      has_entries: true,
      opening_balance,
      month: { statement, categories: categoryTotals },
      year: { statement, categories: categoryTotals },
    } satisfies Schemas["SummaryDto"],
  }],
  [/\/cash-flow$/, {
    data: {
      opening_balance,
      months: Array.from({ length: 12 }, (_, index) => ({ month: index + 1, statement })),
      year: statement,
    } satisfies Schemas["CashFlowDto"],
  }],
  [/\/entries$/, {
    ...listed(entries),
    totals: { income: most * 9, expense: most * 9, investment: most, redemption: most, contribution: most, withdrawal: most },
  }],
  // Which invoice a purchase of today falls in.
  [/\/entries\/[^/]+\/invoice$/, { data: { current: invoice, next: { closing_on: "2026-02-05", due_on: "2026-02-12" } } }],
  [/\/cards$/, {
    data: [
      { id: id(72), name: "Cartão com um nome bastante comprido para caber", limit: most, closing_day: 5, due_day: 12, used: most, available: -35_000, invoice },
    ] satisfies Schemas["CardUsageDto"][],
  }],
  [/\/cards\/[^/]+\/invoices\/[^/]+$/, {
    data: {
      card: { id: id(72), name: "Cartão Azul" },
      summary: invoice,
      previous: { closing_on: "2025-12-05", due_on: "2025-12-12" },
      next: { closing_on: "2026-02-05", due_on: "2026-02-12" },
      entries: [entry(85, { payment_method: "credit_card" })],
      payments: [],
    },
  }],
  [/\/charges$/, {
    data: [charge],
    totals: { late: { charges: 2, amount: most }, late_deactivated: { charges: 1, amount: most } },
    responsibles: [{ ...ana, is_current_user: true }],
  } satisfies Schemas["ChargeListResponse"]],
  [/\/budgets$/, {
    data: {
      amount: most,
      counted: most,
      budgets: [
        {
          budget: { id: id(92), category_id: category.id, version: 1 },
          spending: { category_id: category.id, name: category.name, counted: most, settled: most, is_category_removed: false },
          amount: 80_000_000_000,
          remaining: 80_000_000_000 - most,
          percentage: "124.9",
          status: "exceeded",
        } satisfies Schemas["BudgetUseDto"],
      ],
      without_budget: [{ category_id: id(73), name: category.name, counted: most, settled: 0, is_category_removed: false }],
    },
  }],
  [/\/reserve$/, {
    data: {
      months: 6,
      version: 1,
      saved: 1_800_000,
      target: { amount: most, missing: most, percentage: "60.0", average_expense: most, complete_months: 12, covered_months: "3.5" },
    } satisfies Schemas["ReserveDto"],
  }],
  [/\/card-debts$/, {
    data: [{ id: id(93), version: 1, name: category.name, balance: most, monthly_rate: "99.9999", monthly_payment: most, card: null }],
    plan: { debts: [{ id: id(93), payoff }], total: payoff },
    total: most,
  } satisfies Schemas["CardDebtListResponse"]],
  [/\/loans$/, {
    data: [
      {
        id: id(94),
        version: 1,
        name: "Financiamento com um nome bastante comprido",
        installment: most,
        total_installments: 600,
        paid_installments: 12,
        remaining_installments: 588,
        next_due_on: "2027-01-10",
        due_day: 10,
        outstanding: most * 588,
        monthly_rate: "1.2",
      },
    ],
    total: most * 588,
  } satisfies Schemas["LoanListResponse"]],
  [/\/assets$/, {
    data: [{ id: id(95), version: 1, name: category.name, kind: "equipment", value: most, valued_on: "2026-12-10" }],
    total: most,
  } satisfies Schemas["AssetListResponse"]],
  [/\/net-worth$/, {
    data: { assets: most, investments: most, card_debts: most, loans: most * 600, net_worth: -most * 599 },
  } satisfies Schemas["NetWorthResponse"]],
];

// What a page asks for and is not above would be measured as an error, and not as the page.
async function load(page: Page, path: string, own: typeof answers = []) {
  const unknown: string[] = [];
  await page.route("**/api/**", (route) => {
    const request = route.request();
    const address = new URL(request.url()).pathname.replace("/api/", "");
    const found = [...own, ...answers].find(([pattern]) => pattern.test(address));
    if (found && request.method() === "GET") return route.fulfill({ json: found[1] });
    // The page of the notices says by itself that they were seen.
    if (request.method() === "POST" && address === "owner-notices/seen") return route.fulfill({ status: 204 });
    if (/^(me|finance\/books|assistant|me\/rule-acceptances|sessions\/refresh|opened-invitation)$/.test(address)) return route.fallback();
    unknown.push(`${request.method()} ${address}`);
    return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } });
  });
  await page.goto(path);
  await expect(page.locator("h1").filter({ visible: true })).toBeVisible();
  await page.waitForLoadState("networkidle");
  await expect(page.locator("main [aria-busy=true]").filter({ visible: true })).toHaveCount(0);
  expect.soft(unknown).toEqual([]);
}

async function open(page: Page, path: string, own?: typeof answers) {
  await largeText(page);
  await load(page, path, own);
}

const pages = {
  Início: "/",
  Agenda: "/agenda",
  "Agenda em mês": "/agenda?visao=mes",
  "Follow-ups": "/agenda?ver=follow-ups",
  Aniversários: "/agenda?ver=aniversarios",
  Clientes: "/clientes",
  "a ficha do cliente": `/clientes/${id(30)}`,
  "Negócios em quadro": "/negocios",
  "Negócios em lista": "/negocios?ver=lista",
  "a ficha do negócio": `/negocios/${id(40)}`,
  "Visão geral": "/financeiro?livro=empresa&ano=2026&mes=12",
  Lançamentos: "/financeiro/lancamentos?livro=empresa&ano=2026&mes=12",
  Avisos: "/financeiro/avisos?livro=empresa",
  Cartões: "/financeiro/cartoes?livro=empresa",
  Fatura: `/financeiro/cartoes?livro=empresa&cartao=${id(72)}&fatura=2026-01-05`,
  "Fluxo de caixa": "/financeiro/fluxo-de-caixa?livro=empresa&ano=2026",
  Metas: "/financeiro/metas?livro=empresa&ano=2026&mes=12",
  Dívidas: "/financeiro/dividas?livro=empresa",
  Patrimônio: "/financeiro/patrimonio?livro=empresa",
  Conciliação: "/financeiro/conciliacao?livro=empresa&ano=2026",
  Comissões: "/financeiro/comissoes",
  "Importar extrato": "/financeiro/importar?livro=empresa",
  "Ajustes do Financeiro": "/financeiro/ajustes?livro=empresa",
  Configurações: "/configuracoes",
  Perfil: "/configuracoes/perfil",
  Segurança: "/configuracoes/seguranca",
  "Atividade da conta": "/configuracoes/seguranca/atividade",
  Membros: "/configuracoes/membros",
  Funil: "/configuracoes/funil",
  "Formulários do site": "/configuracoes/formularios",
  "Plano e uso": "/configuracoes/plano",
  Auditoria: "/configuracoes/auditoria",
};

for (const [name, path] of Object.entries(pages)) {
  test(`large text loses nothing in ${name}`, async ({ page }) => {
    await open(page, path);
    await expectNothingLost(page);
  });
}

test("large text loses nothing in Visão geral with every row open", async ({ page }) => {
  await open(page, pages["Visão geral"]);
  await openAll(page);
  await expect(page.getByRole("button", { name: "Ver em tabela" })).toBeVisible();
  await expectNothingLost(page);
});

test("large text loses nothing in Segurança with few codes left, closed and with every row open", async ({ page }) => {
  await open(page, pages.Segurança, [[/^two-factor$/, { data: { enabled: true, recovery_codes_left: 3 } }]]);
  await expect(page.getByText("Restam poucos códigos", { exact: true })).toBeVisible();
  await expectNothingLost(page);
  await openSecurityRows(page);
  await expectNothingLost(page);
});

test("large text loses nothing in Dívidas with the extra payment open", async ({ page }) => {
  await open(page, pages.Dívidas);
  await page.getByRole("button", { name: /^E se você pagar mais por mês/ }).click();
  await expect(page.getByLabel(/^Pagamento extra/)).toBeVisible();
  await expectNothingLost(page);
});

for (const [path, section] of [[pages["a ficha do negócio"], "Participantes"]]) {
  test(`large text keeps the links to write and to call in place in ${section}`, async ({ page }) => {
    await open(page, path);
    await openAll(page);
    const area = page.getByRole("region", { name: section, exact: true });
    for (const [name, address] of [[/^Escrever no WhatsApp: /, "https://wa.me/5562999990000"], [/^Ligar: /, "tel:+5562999990000"]] as const) {
      const link = area.getByRole("link", { name }).first();
      await expect(link).toHaveAttribute("href", address);
      expect((await link.boundingBox())!.height).toBeGreaterThanOrEqual(44);
    }
    await expectNothingLost(page);
    if (section !== "Participantes") return;
    const more = area.getByRole("button", { name: /^Mais ações de / }).first();
    await expectInReach(more);
    await more.click();
    await expect(area.getByRole("button", { name: /^Remover do negócio/ }).first()).toBeVisible();
    await expectNothingLost(page);
  });
}

// The search answers as the API: one stage has the deal, and it is not the one in view.
const board = (found: string | undefined) => ({
  data: stages.map((stage) => {
    const deals = found && stage.id !== found ? [] : [card(41, stage.id)];
    return { stage, total: deals.length, deals };
  }),
});

for (const large of [true, false]) {
  test(`at 320 px${large ? " with large text" : ""}, a search takes the board to the stage that has the deal, and back`, async ({ page }) => {
    if (large) await largeText(page);
    else await page.setViewportSize({ width: 320, height: 800 });
    await load(page, pages["Negócios em quadro"]);
    await page.route(/\/api\/deals\/board/, (route) =>
      route.fulfill({ json: board(new URL(route.request().url()).searchParams.has("customer") ? id(22) : undefined) }),
    );
    const stage = page.getByRole("combobox", { name: "Etapa", exact: true }).locator("option:checked");
    const expectInView = async (name: string) => {
      const column = page.getByRole("region", { name, exact: true });
      await expect.poll(async () => {
        const { x, width } = (await column.boundingBox())!;
        return x >= 0 && x + width <= 320;
      }).toBe(true);
    };
    const field = page.getByLabel("Buscar por cliente");

    await field.fill("Bia");
    await expect(stage).toHaveText("Documentação (1)");
    await expectInView("Documentação");
    await expect(field).toBeFocused();
    await expect(page.getByText("Mostrando a etapa Documentação.")).toHaveCount(1);
    if (large) await expectNothingLost(page);
    else await expectAccessible(page, 320);

    await field.fill("");
    await expect(stage).toHaveText(/^Novo /);
    await expectInView("Novo");
    await expect(field).toBeFocused();
  });
}

test("large text keeps the main customer's number, to write and to call, at the top of the deal", async ({ page }) => {
  await open(page, pages["a ficha do negócio"]);
  const top = page.getByRole("main").locator("header").filter({ visible: true });
  await expect(top.getByText("(62) 99999-0000", { exact: true })).toBeVisible();
  for (const [name, address] of [[`Escrever no WhatsApp: ${longName} (abre em nova aba)`, "https://wa.me/5562999990000"], [`Ligar: ${longName}`, "tel:+5562999990000"]] as const) {
    const link = top.getByRole("link", { name, exact: true });
    await expect(link).toHaveAttribute("href", address);
    expect((await link.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  }
  await expectNothingLost(page);
  await expectAccessible(page, 320);
});

test("large text keeps the number of a customer apart from the card, which opens the record", async ({ page }) => {
  await open(page, pages.Clientes);
  const row = page.getByRole("main").getByRole("listitem").filter({ hasText: longName, visible: true });
  const number = row.getByRole("link", { name: `(62) 99999-0000, escrever no WhatsApp: ${longName} (abre em nova aba)`, exact: true });
  await expect(number).toHaveAttribute("href", "https://wa.me/5562999990000");
  const box = (await number.boundingBox())!;
  expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(44);
  // Nothing of the card is over the number: the tap on it would open the record.
  await number.click({ trial: true });
  await expectNothingLost(page);
  await expectAccessible(page, 320);
  // By the place and not by the element: the link of the card is over its labels.
  const tag = (await row.getByText(label.name).boundingBox())!;
  await page.mouse.click(tag.x + tag.width / 2, tag.y + tag.height / 2);
  await expect(page).toHaveURL(new RegExp(`/clientes/${contact.id}$`));
});

const inLongStage = { ...cards[0], stage_id: stages[1].id };
const longStage: typeof answers = [
  [/^deals$/, listed([inLongStage], { counts: dealCounts([inLongStage]) })],
  [new RegExp(`^deals/${deal.id}$`), { data: { ...deal, stage_id: stages[1].id } satisfies Schemas["DealDto"] }],
];

for (const name of ["Negócios em lista", "a ficha do negócio"] as const) {
  test(`large text shows the whole name of a long stage in ${name}`, async ({ page }) => {
    await open(page, pages[name], longStage);
    await expect(page.locator("main [data-slot=badge]").filter({ hasText: stages[1].name, visible: true })).toBeVisible();
    await expectNothingLost(page);
  });
}

// With the common text too. The name has the 40 characters of the limit, and is wider than the card.
test("a long stage stays inside its card at 320 px", async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 800 });
  const name = "Documentação com o comprador, aguardando";
  await load(page, pages["Negócios em lista"], [
    ...longStage,
    [/^stages$/, { data: stages.map((stage, index) => (index === 1 ? { ...stage, name } : stage)) }],
  ]);
  const card = page.locator("main [data-deal] [data-slot=card]");
  const badge = card.locator("[data-slot=badge]").filter({ hasText: name });
  const [inner, outer] = [(await badge.boundingBox())!, (await card.boundingBox())!];
  expect(inner.x + inner.width).toBeLessThanOrEqual(outer.x + outer.width - 12);
  await expectAccessible(page, 320);
});

// Near its end the card of what is missing says it in another way.
test("large text loses nothing in a deal that says early what closing asks for", async ({ page }) => {
  const early = { ...deal, stage_id: stages[0].id } satisfies Schemas["DealDto"];
  await open(page, `/negocios/${deal.id}`, [[new RegExp(`^deals/${deal.id}$`), { data: early }]]);
  await expect(page.getByText(/^Para fechar, você vai precisar do CPF, do RG e do endereço de quem compra\./)).toBeVisible();
  await expectNothingLost(page);
});

// The filters of Clientes and Negócios apply at once, and have no footer.
const showResults = "Ver resultados";
// The page, the button, which is also the name of the sheet, and what ends the sheet when it is not the button of its footer.
const sheets: [string, string, string?][] = [
  ["/clientes", "Novo cliente"],
  ["/clientes", "Filtros", showResults],
  ["/negocios", "Novo negócio"],
  ["/negocios", "Filtros", showResults],
  ["/financeiro/lancamentos?livro=empresa&ano=2026&mes=12", "Novo lançamento"],
  ["/financeiro/lancamentos?livro=empresa&ano=2026&mes=12", "Filtros"],
  ["/financeiro/avisos?livro=empresa", "Nova cobrança"],
  ["/financeiro/dividas?livro=empresa", "Nova dívida"],
  ["/configuracoes/membros", "Convidar pessoa"],
  ["/configuracoes/funil", "Nova etiqueta"],
  ["/configuracoes/formularios", "Novo formulário"],
];

for (const [path, button, last] of sheets) {
  test(`large text loses nothing in the sheet ${button} of ${path.split("?")[0]}`, async ({ page }) => {
    await open(page, path);
    await page.getByRole("button", { name: button, exact: true }).first().click();
    const sheet = page.getByRole("dialog", { name: button });
    const end = last ? sheet.getByRole("button", { name: last }) : sheet.locator("[data-slot=form-sheet-footer] button[type=submit]");
    // Some forms read before they are drawn: until then only their skeleton would be measured.
    await expect(end).toBeVisible();
    await expectNothingLost(page, end);
  });
}

test("large text loses nothing in a new entry with its two groups open", async ({ page }) => {
  await open(page, "/financeiro/lancamentos?livro=empresa&ano=2026&mes=12");
  await page.getByRole("button", { name: "Novo lançamento", exact: true }).first().click();
  const sheet = page.getByRole("dialog", { name: "Novo lançamento" });
  await sheet.getByRole("button", { name: /^Mais detalhes/ }).click();
  await sheet.getByRole("button", { name: /Mudar$/ }).click();
  await expect(sheet.getByLabel("Conta ou cartão")).toBeVisible();
  await sheet.getByRole("checkbox", { name: "Parcelar" }).click();
  await expect(sheet.getByLabel("Número de parcelas")).toBeVisible();
  await expectNothingLost(page, sheet.locator("[data-slot=form-sheet-footer] button[type=submit]"));
  await expectAccessible(page, 320);
});

for (const [path, name, route, doubt] of [
  ["/clientes", "Novo cliente", "contacts", "o cliente foi cadastrado. Verifique sua conexão e toque de novo em Salvar: se ele já estiver em Clientes, você verá o cadastro antes."],
  ["/negocios", "Novo negócio", "deals", "o negócio foi criado. Verifique sua conexão e toque de novo em Salvar, sem mudar nada: ele não será criado duas vezes."],
]) {
  test(`large text loses nothing when nobody knows whether ${name} was saved`, async ({ page }) => {
    await open(page, path);
    await page.route("**/api/contacts/matches", (request) => request.fulfill({ json: { data: [] } }));
    // The lists are read from the same address.
    const sent: { action_id?: string }[] = [];
    await page.route(`**/api/${route}`, (request) => {
      if (request.request().method() !== "POST") return request.fallback();
      sent.push(request.request().postDataJSON());
      return request.abort();
    });
    await page.getByRole("button", { name, exact: true }).first().click();
    const sheet = page.getByRole("dialog", { name });
    const register = sheet.getByRole("button", { name: "Cadastrar novo cliente" });
    if (route === "deals") await register.click();
    await sheet.getByLabel("Nome", { exact: true }).fill(longName);
    await sheet.getByLabel("WhatsApp", { exact: true }).fill("62999990000");
    if (route === "deals") await sheet.getByRole("radio", { name: "Comprar" }).click();
    const save = sheet.locator("[data-slot=form-sheet-footer] button[type=submit]");
    await save.click();
    const notice = sheet.getByRole("alert");
    await expect(notice).toHaveText(`Não deu para confirmar se ${doubt}`);
    await expect(sheet.locator("[data-slot=save-failure]")).toBeFocused();
    await expect(notice).toBeInViewport({ ratio: 0.99 });
    await expectNothingLost(page, save);
    await expectAccessible(page, 320);
    if (route !== "deals") return;

    // The person may have been registered with the deal: the same try goes again, and nothing asks about them.
    const found = { id: id(33), name: longName, whatsapp: "+5562999990000", reasons: ["whatsapp"] };
    await page.route("**/api/contacts/matches", (request) => request.fulfill({ json: { data: [found] } }));
    await save.click();
    await expect.poll(() => sent.length).toBe(2);
    expect(sent[0]?.action_id).toBeTruthy();
    expect(sent[1]).toEqual(sent[0]);
    await expect(notice).toHaveText(`Não deu para confirmar se ${doubt}`);
    await expect(sheet.getByRole("heading", { name: "Esta pessoa já está cadastrada?" })).toHaveCount(0);

    await sheet.getByLabel("Nome", { exact: true }).fill(`${longName} Filho`);
    await expect(save).toHaveAccessibleDescription(/^O negócio de antes pode já ter sido criado\./);
    await expectNothingLost(page, save);
    await expectAccessible(page, 320);
  });
}

const elsewhere = "Texto que o outro aparelho salvou antes, também comprido, com condomínio e financiamento. ".repeat(3).trim();

for (const { path, route, opener, field, before, kept, record } of [
  {
    path: "/clientes/",
    route: "contacts",
    opener: "Editar Perfil e origem",
    field: "Anotações (opcional)",
    before: contact.notes,
    kept: "As anotações que você digitou continuam aqui. As outras mudanças serão perdidas.",
    record: { ...contact, version: 2, notes: elsewhere },
  },
  {
    path: "/negocios/",
    route: "deals",
    opener: "Editar Descrição",
    field: "Descrição",
    before: deal.description,
    kept: "O que você digitou continua aqui.",
    record: { ...deal, version: 2, description: elsewhere },
  },
]) {
  test(`large text loses nothing when another device saved first: ${opener}`, async ({ page }) => {
    await open(page, `${path}${record.id}`);
    await openAll(page);
    await page.route(`**/api/${route}/${record.id}`, (request) =>
      request.request().method() === "GET"
        ? request.fulfill({ json: { data: record } })
        : request.fulfill({ status: 409, json: { error: { code: "conflict", message: "Mudou", field: null } } }),
    );
    await page.getByRole("button", { name: opener, exact: true }).click();
    const text = page.getByRole("textbox", { name: field, exact: true });
    await expect(text).toHaveValue(before ?? "");
    await text.fill(reason);
    if (route === "contacts") await page.getByLabel("Base legal").selectOption("consent");
    const form = page.locator("form").filter({ has: text });
    const save = form.getByRole("button", { name: "Salvar", exact: true });
    await save.click();
    const again = page.getByRole("button", { name: "Recarregar", exact: true });
    await expect(again).toHaveAccessibleDescription(kept);
    await expect(page.locator("[data-slot=save-failure]")).toBeFocused();
    await expectNothingLost(page, again);
    await expectAccessible(page, 320);

    await again.click();
    await expect(text).toBeFocused();
    await expect(text).toHaveValue(reason);
    await expect(text).toHaveAccessibleDescription(/^Este texto mudou em outro lugar\./);
    await expect(form.getByText("Salvo agora", { exact: true })).toBeVisible();
    await expect(form.getByText(elsewhere, { exact: true })).toBeVisible();
    await expectNothingLost(page, save);
    await expectAccessible(page, 320);
  });
}

const other: Schemas["ContactDto"] = {
  ...contact,
  id: id(32),
  name: "Beatriz Inventada",
  whatsapp: "+5562988880000",
  email: "beatriz.outra.com.endereco.comprido@exemplo.com",
  document: null,
  street: "Avenida Inventada de Nome Comprido",
  notes: "Prefere casa perto da escola, com quintal.",
  // The other record does not have it.
  external_reference: "CLIENTE-INVENTADA-2026-000123",
};
const ofPrivacy: typeof answers = [
  [/^contacts$/, listed([contact, other])],
  [/^contacts\/removed$/, listed([
    { id: id(30), name: longName, whatsapp_last_digits: "0000", removed_at: occurred_at, takes_a_request: true, has_open_request: true },
    { id: id(32), name: "Davi Modelo", whatsapp_last_digits: null, removed_at: occurred_at, takes_a_request: true, has_open_request: false },
    { id: id(33), name: "Caio Exemplo", whatsapp_last_digits: "0001", removed_at: occurred_at, takes_a_request: false, has_open_request: false },
  ] satisfies Schemas["RemovedContactDto"][])],
  [new RegExp(`^contacts/${other.id}$`), { data: other }],
  [/\/anonymize$/, {
    data: {
      rentals: [],
      erased_rental_files: [],
      leaving_units: [],
      deals_with_other_people: [
        { id: id(40), property_title: title, is_removed: false, has_left: false },
        { id: id(44), property_title: title, is_removed: true, has_left: false },
      ],
      properties: [],
      kept_property_files: [],
      kept_property_photos: [],
      erased_property_authorizations: [],
      erases_waiting_files: false,
      waits_for_rental: false,
      kept_property_authorizations: [],
      arrived_from: [],
      same_person: [],
    } satisfies Schemas["AnonymizationPreviewDto"],
  }],
];
const reason = "Combinado na reunião de hoje, com todos presentes. ".repeat(6).trim();
const request: Schemas["OwnershipRequestDto"] = {
  id: id(100),
  to: "agency",
  requested_by_id: ana.id,
  reason,
  created_at: occurred_at,
  can_answer: true,
  can_cancel: false,
  contact_id: id(30),
  contact_name: longName,
  broker_id: caio.id,
  status: "open",
};
const notice: Schemas["OwnerNoticeDto"] = {
  id: id(101),
  kind: "contact_edited",
  actor_id: caio.id,
  left_deal: false,
  is_seen: false,
  waits_in_departures: false,
  occurred_at,
  about: {
    contact_id: id(30),
    contact_name: longName,
    is_contact_removed: false,
    deal: null,
    fields: ["name", "whatsapp", "email", "document", "rg_issuer", "address"],
    previous: { name: other.name, whatsapp: other.whatsapp, email: other.email },
  },
};
const erasure: Schemas["ErasureDto"] = {
  id: id(102),
  contact_id: id(30),
  contact_name: longName,
  is_contact_removed: false,
  is_only_agency_copy: false,
  waits_for_property_copy: false,
  broker_id: caio.id,
  requested_by_id: ana.id,
  reason,
  status: "open",
  created_at: occurred_at,
  contest_until: "2026-12-20",
  attach_needs_password: true,
  can_contest: false,
  can_attach: false,
  can_cancel: true,
  can_open_document: false,
  can_answer_closing: true,
  waits_for_answer: true,
  waiting_since: occurred_at,
  is_late: true,
  nobody_can_answer: false,
  closings: [
    {
      closing_id: id(103),
      deal_id: id(40),
      property_title: title,
      closed_on: "2026-12-20",
      closed_by_id: caio.id,
      recorded_at: occurred_at,
      is_confirmed: false,
      keeps_until: "2099-12-20",
    },
  ],
};
const ofAgency: typeof answers = [
  [/^contacts\/ownership-reviews$/, listed([
    { contact_id: id(30), name: longName, owner_id: caio.id, registered_at: occurred_at, is_repeated: true, older_contact_id: other.id },
  ] satisfies Schemas["OwnershipReviewDto"][])],
  [/^ownership-requests$/, listed([
    request,
    { ...request, id: id(104), can_answer: false, status: "refused", answered_by_id: caio.id, answered_at: occurred_at },
  ] satisfies Schemas["OwnershipRequestDto"][])],
  [/^owner-notices$/, listed([notice, { ...notice, id: id(105), kind: "contact_merged", is_seen: true }])],
  [/^erasure-requests$/, listed([
    erasure,
    { ...erasure, id: id(106), can_answer_closing: false, waits_for_answer: false, is_late: false, closings: [], can_attach: true, contest_until: "2099-01-03" },
  ] satisfies Schemas["ErasureDto"][])],
  ...ofPrivacy,
];
const agencyPages = {
  "Quem trouxe: revisar": "/clientes/revisar",
  "Pedidos sobre quem trouxe": "/clientes/pedidos",
  "Avisos sobre os seus clientes": "/clientes/avisos",
  "Pedidos para apagar dados": "/clientes/apagamentos",
  "Clientes removidos": "/clientes/removidos",
  "o Início da imobiliária": "/",
};
for (const [name, path] of Object.entries(agencyPages)) {
  test(`large text loses nothing in ${name}`, async ({ page }) => {
    await asAgency(page);
    await open(page, path, ofAgency);
    await expectNothingLost(page);
  });
}

// Not of large text: here because it needs the same full account, and a read of what is turned off would be unknown above.
// "imóveis" is a word of today, "Imóveis" is the area.
const areaOfNew = /Imóveis/;
const nameOfNew = /aluguel|aluguéis|locaç|empreendimento|captador|quem saiu|suas saídas|sair da imobiliária/i;
// The address, and what only that page shows once it was read.
const pagesOfToday: [string, string][] = [
  ["/", "Ligar para confirmar a visita de sábado"],
  ["/clientes", longName],
  ["/negocios", longName],
  ["/agenda?ver=follow-ups", "Ligar para confirmar a visita de sábado"],
  ["/financeiro?livro=empresa&ano=2026&mes=12", category.name],
  ["/configuracoes", "Membros"],
  ["/configuracoes/membros", caio.name],
  ["/configuracoes/seguranca?pagina=2", "Safari no iPhone"],
  ["/configuracoes/funil", stages[1].name],
];
const ofKind: Record<"individual" | "agency", typeof answers> = {
  individual: [],
  agency: [
    [/^stages$/, { data: stages.map((stage) => ({ ...stage, simple_stage: "visit" })) satisfies Schemas["StageDto"][] }],
    [/^agency-rule$/, { data: {} } satisfies Schemas["AgencyRuleResponse"]],
    [/^member-departures$/, listed([])],
    ...ofAgency,
  ],
};
// The server gives the permissions of Imóveis with the switch on or off.
async function signIn(page: Page, kind: keyof typeof ofKind, properties_enabled: boolean, more: Partial<Schemas["CurrentUserDto"]> = {}) {
  const permissions = [...(owner.workspace?.permissions ?? []), "property:read", "property:write", "property:manage"];
  const data = {
    ...owner,
    properties_enabled,
    can_register_properties: properties_enabled,
    workspaces: owner.workspaces?.map((account) => ({ ...account, kind })),
    workspace: { ...owner.workspace, permissions },
    ...more,
  };
  await page.route("**/api/me", (route) => route.fulfill({ json: { data } }));
  await page.setViewportSize({ width: 360, height: 800 });
}
const menuItem = (page: Page) =>
  page.getByRole("navigation").getByRole("link", { name: "Imóveis", exact: true }).filter({ visible: true });

for (const kind of ["individual", "agency"] as const) {
  for (const [path, content] of pagesOfToday) {
    test(`with everything new turned off, nothing of it is named in ${path.split("?")[0]}: ${kind}`, async ({ page }) => {
      await signIn(page, kind, false);
      await load(page, path, ofKind[kind]);
      await expect(page.getByText(content).filter({ visible: true }).first()).toBeVisible();
      await expect(menuItem(page)).toHaveCount(0);
      await expect(page.locator('a[href^="/imoveis"], a[href*="/saida"], a[href$="/sair"]')).toHaveCount(0);
      expect(await page.locator("body").innerText()).not.toMatch(areaOfNew);
      expect(await page.locator("body").innerText()).not.toMatch(nameOfNew);
    });
  }

  // The proof of the scenes above: with the same permissions, only the switch is different.
  test(`with Imóveis turned on, the menu has it: ${kind}`, async ({ page }) => {
    await signIn(page, kind, true);
    await load(page, "/configuracoes", ofKind[kind]);
    await expect(menuItem(page)).toBeVisible();
    expect(await page.locator("body").innerText()).toMatch(areaOfNew);
  });
}

test("with Imóveis turned on, the stages say what the captor of a property sees", async ({ page }) => {
  await signIn(page, "agency", true);
  await load(page, "/configuracoes/funil", ofKind.agency);
  await expect(page.getByText(/^O captador de um imóvel vê só estas etapas/)).toBeVisible();
});

const noProperties: typeof answers = [
  [/^properties$/, listed([])],
  [/^properties\/(authorization|rental)-notices$/, listed([])],
];
const lateMonth: Schemas["AccountRentalMonthDto"] = {
  code: "IM-0001",
  title,
  property_id: id(110),
  rental_id: id(111),
  month: {
    month: "2026-11",
    version: 0,
    situation: "late",
    rent_receiver: "broker",
    total_cents: 250_000,
    due_on: "2026-11-10",
    days_late: 12,
    missing_cents: 250_000,
    late_cents: 250_000,
    excess_cents: 0,
    to_transfer_cents: 0,
    transfer_on: null,
    advanced_cents: 0,
    fee_to_receive_cents: 0,
    is_to_check: false,
  },
};
const asAdmin = { ...owner.workspace!, role: "admin" };

// The same person, account and page twice, with only one switch different. `read` is there both times, and what the
// switch asks the API for is answered only with it on: asked for before, it would be unknown.
const switches: {
  name: string;
  kind: keyof typeof ofKind;
  hasProperties: boolean;
  path: string;
  account?: Partial<Schemas["CurrentUserDto"]>;
  on: Partial<Schemas["CurrentUserDto"]>;
  own: typeof answers;
  ofSwitch: typeof answers;
  read: string;
  link: string;
}[] = [
  {
    name: "Empreendimentos",
    kind: "individual",
    hasProperties: true,
    path: "/",
    on: { developments_enabled: true },
    own: noProperties,
    ofSwitch: [[/^developments(\/price-list-notices)?$/, listed([])]],
    read: "Cadastrar imóvel",
    link: "Cadastrar empreendimento",
  },
  {
    name: "the months of the rentals",
    kind: "individual",
    hasProperties: true,
    path: "/",
    on: { rental_months_enabled: true },
    own: noProperties,
    ofSwitch: [[/^properties\/rental-month-notices$/, listed([lateMonth])]],
    read: "Cadastrar imóvel",
    link: "Ver aluguéis em atraso",
  },
  {
    // The owner of an agency has no departure: only somebody else finds the way out.
    name: "departures",
    kind: "agency",
    hasProperties: false,
    path: "/configuracoes/membros",
    account: { workspace: asAdmin },
    on: { departures_enabled: true },
    own: [[/^members$/, listed([{ ...members[0], role: "admin" }, { ...members[1], role: "owner" }] satisfies Schemas["MemberDto"][])]],
    ofSwitch: [],
    read: caio.name,
    link: "Ver o que acontece",
  },
];

for (const { name, kind, hasProperties, path, account, on, own, ofSwitch, read, link } of switches) {
  test(`only with its own switch turned on, ${name} is named in ${path}: ${kind}`, async ({ page }) => {
    const shown = page.getByText(read).filter({ visible: true }).first();
    const way = page.getByRole("link", { name: link, exact: true });

    await signIn(page, kind, hasProperties, account);
    await load(page, path, [...own, ...ofKind[kind]]);
    await expect(shown).toBeVisible();
    await expect(way).toHaveCount(0);
    expect(await page.locator("body").innerText()).not.toMatch(nameOfNew);

    await signIn(page, kind, hasProperties, { ...account, ...on });
    await load(page, path, [...ofSwitch, ...own, ...ofKind[kind]]);
    await expect(shown).toBeVisible();
    await expect(way.first()).toBeVisible();
    expect(await page.locator("body").innerText()).toMatch(nameOfNew);
  });
}

const submitOf = (page: Page) => page.getByRole("dialog").locator("[data-slot=form-sheet-footer] button[type=submit]");
const button = (page: Page, name: string | RegExp) =>
  page.getByRole("button", { name, exact: true }).filter({ visible: true }).first();
const step = (page: Page, name: string | RegExp) => page.getByRole("heading", { name });

// The page, the button that opens the sheet, and what the page reads besides.
const flows: [string, string | RegExp, typeof answers][] = [
  [`/clientes/${id(30)}`, "Exportar dados", ofPrivacy],
  [`/clientes/${id(30)}`, "Anonimizar", ofPrivacy],
  [`/negocios/${id(40)}`, "Fechar negócio", []],
  ["/financeiro/comissoes", /^Revisar /, []],
  [`/financeiro/cartoes?livro=empresa&cartao=${id(72)}&fatura=2026-01-05`, "Registrar pagamento", []],
];
for (const [path, name, own] of flows) {
  test(`large text loses nothing in the sheet of ${name}`, async ({ page }) => {
    await open(page, path, own);
    if (path === pages["a ficha do cliente"]) await openAll(page);
    await button(page, name).click();
    await expect(submitOf(page)).toBeEnabled();
    await expectNothingLost(page, submitOf(page));
  });
}

const heic = (name: string) => ({ name, mimeType: "image/heic", buffer: Buffer.from("HEIC") });

// With the click of a person: the refusal comes into view only for who is still at the button.
async function chooseFile(page: Page, opener: Locator, file: ReturnType<typeof heic>) {
  const chooser = page.waitForEvent("filechooser");
  await opener.click();
  await (await chooser).setFiles(file);
}

test("large text loses nothing when a file of a customer is refused, and the refusal is in view", async ({ page }) => {
  await open(page, `/clientes/${id(30)}`);
  await openAll(page);
  await page.getByLabel("Tipo do documento").selectOption("RG ou CNH");
  await chooseFile(page, button(page, "Escolher arquivo"), heic("IMG_0001.HEIC"));
  const refusal = page.getByRole("alert").filter({ hasText: "Fotos HEIC ainda não são aceitas. Envie o documento em PDF" });
  await expect(refusal).toBeInViewport({ ratio: 0.99 });
  await expectNothingLost(page);
});

test("large text loses nothing when a file of a form is refused, with another one chosen before", async ({ page }) => {
  await asAgency(page);
  await open(page, "/clientes/apagamentos", ofAgency);
  await button(page, "Anexar pedido escrito").click();
  const field = page.getByRole("dialog").getByRole("button", { name: /^Pedido escrito da pessoa: / });
  await chooseFile(page, field, { ...heic("pedido.pdf"), mimeType: "application/pdf" });
  await expect(field).toHaveText("Trocar arquivo");
  const name = "foto_do_pedido_escrito_e_assinado_pela_pessoa_no_escritorio.HEIC";
  await chooseFile(page, field, heic(name));
  const refusal = page.getByRole("dialog").getByRole("alert").filter({ hasText: `${name} não entrou, e o arquivo de antes continua.` });
  await expect(refusal).toBeVisible();
  await expectNothingLost(page, submitOf(page));
});

test("large text loses nothing while a deal is moved to Perdido", async ({ page }) => {
  await open(page, `/negocios/${id(40)}`);
  await button(page, "Mover para").click();
  await page.getByRole("dialog").getByRole("radio", { name: "Perdido", exact: true }).click();
  await expectNothingLost(page, submitOf(page));
  await submitOf(page).click();
  await expect(page.getByRole("dialog", { name: /como perdido$/ })).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(1);
  await page.getByRole("radio", { name: "Outro", exact: true }).click();
  await expect(page.getByLabel("Conte o que aconteceu")).toBeVisible();
  await expectNothingLost(page, submitOf(page));
});

test("large text loses nothing in the question before a customer is removed", async ({ page }) => {
  await open(page, `/clientes/${id(30)}`, ofPrivacy);
  await openAll(page);
  await button(page, "Remover cliente").click();
  const question = page.getByRole("alertdialog", { name: `Remover ${longName}?` });
  await expect(question).toBeVisible();
  await expectNothingLost(page, question.getByRole("button", { name: "Remover" }));
});

test("large text loses nothing while two records are merged", async ({ page }) => {
  await open(page, `/clientes/${id(30)}`, ofPrivacy);
  await openAll(page);
  // A POST that only reads: `load` answers the GETs.
  await page.route("**/api/contacts/*/merge-comparison", (route) =>
    route.fulfill({ json: { data: { different: [] } } satisfies { data: Schemas["MergeComparisonDto"] } }),
  );
  await button(page, "Unir com outro cadastro").click();
  const sheet = page.getByRole("dialog", { name: "Unir cadastros" });
  await sheet.getByRole("searchbox").fill("inventada");
  await expect(sheet.getByRole("button", { name: /^Beatriz/ })).toBeVisible();
  await expectNothingLost(page);
  await sheet.getByRole("button", { name: /^Beatriz/ }).click();
  await expect(sheet.getByText("Vem do outro cadastro")).toBeVisible();
  await expectNothingLost(page, submitOf(page));
  await submitOf(page).click();
  await expect(page.getByRole("alertdialog")).toBeVisible();
  await expectNothingLost(page, page.getByRole("alertdialog").getByRole("button", { name: "Unir cadastros" }));
});

// Not the step of the columns: its table scrolls to the side, inside a region of its own.
test("large text loses nothing while a statement is imported", async ({ page }) => {
  // With the longest warning: the one of the rents too.
  await signIn(page, "individual", true, { rental_months_enabled: true });
  await open(page, "/financeiro/importar?livro=empresa", [[/^properties\/rental-month-notices$/, listed([lateMonth])]]);
  const line = (number: number, more: Partial<Schemas["StatementLineDto"]> = {}): Schemas["StatementLineDto"] => ({
    number,
    date: "2026-12-10",
    description: longText,
    amount: most,
    direction: "out",
    situation: "new",
    ...more,
  });
  const lines = [
    line(1),
    line(2, { situation: "similar", similar: { id: id(80), date: "2026-12-09", description: longText, amount: most, kind: "awaited_commission", status: "pending", can_settle: true } }),
    line(3, { situation: "already_imported", date: "2026-12-01" }),
    line(4, { situation: "error", date: null, amount: null, direction: null, reason: "Data inválida: 31/02/2026" }),
  ];
  const statement = { id: id(110), format: "ofx", account, expires_at: "2099-12-24T12:00:00Z", lines };
  await page.route(/\/statement-imports(\/.*)?(\?.*)?$/, (route) => {
    if (route.request().url().includes("/confirmation")) {
      return route.fulfill({ json: { data: { entries: 1, settled_entries: 0, newest_on: "2026-12-10", other_amounts: [] } } });
    }
    if (route.request().method() === "GET") return route.fulfill({ json: { data: statement } });
    return route.fulfill({ status: 201, json: { data: { import: statement } } });
  });
  const choosing = page.waitForEvent("filechooser");
  await button(page, "Escolher arquivo").click();
  await (await choosing).setFiles({ name: "extrato-de-dezembro-do-banco.ofx", mimeType: "", buffer: Buffer.from("OFXHEADER:100") });
  await expectNothingLost(page, button(page, "Continuar"));
  await button(page, "Continuar").click();
  await expect(step(page, "Confira o que vai entrar")).toBeVisible();
  await expect(page.getByText(/^Desmarque os aluguéis de imóveis de outras pessoas/)).toBeVisible();
  await page.getByRole("radio", { name: "É esta comissão" }).click();
  await expect(page.getByText(/passa a Efetivado em/)).toBeVisible();
  await expectNothingLost(page, button(page, "Importar 1 lançamento e efetivar 1 comissão"));
  await page.getByRole("radio", { name: "Deixar de fora" }).click();
  await button(page, "Importar 1 lançamento").click();
  await button(page, "Definir categoria").click();
  const sheet = page.getByRole("dialog", { name: "Definir categoria" });
  await sheet.getByLabel(/^Saídas/).selectOption(category.id);
  await expectNothingLost(page, submitOf(page));
  await submitOf(page).click();
  await button(page, "Importar 1 lançamento").click();
  await expect(step(page, "Importação concluída")).toBeVisible();
  await expectNothingLost(page);
});

test("large text loses nothing while the money of a commission may already be in the book", async ({ page }) => {
  await open(page, "/financeiro/comissoes");
  const similar_income = { id: id(80), amount: most, date: "2026-12-10", description: longText, count: 2, status: "settled" };
  await page.route("**/api/finance/commissions/*/confirmation", (route) =>
    route.fulfill({ status: 409, json: { error: { code: "similar_income", message: "Já existe.", field: null, similar_income } } }),
  );
  await button(page, /^Revisar /).click();
  await submitOf(page).click();
  await expect(page.getByRole("group", { name: "Este dinheiro já está no livro?" })).toBeFocused();
  await expectNothingLost(page, button(page, "É outro dinheiro"));
  await button(page, "É esta comissão").click();
  await expect(page.getByRole("group", { name: "Para não contar duas vezes" })).toBeFocused();
  await expectNothingLost(page, button(page, "Voltar à pergunta"));
});

test("large text loses nothing in the fees of the rentals, their sheet and its question", async ({ page }) => {
  const fee: Schemas["RentalFeeDto"] = {
    id: id(112),
    status: "to_review",
    kind: "administration",
    property_code: "IM-0042",
    month: "2026-11",
    happened_on: "2026-12-10",
    amount: most,
  };
  const inBook = { confirmed_amount: most, book: { id: "empresa", name: account.name }, entry_on: "2026-12-10" };
  const waits = { counts: { to_review: 1, issues: 1 } };
  await signIn(page, "individual", true, { rental_fees_enabled: true });
  await largeText(page);
  for (const [view, shown] of [
    ["pendencias", { ...fee, ...inBook, status: "issue", amount: 0 }],
    ["confirmadas", { ...fee, ...inBook, status: "confirmed" }],
    ["descartadas", { ...fee, status: "discarded" }],
    ["a-revisar", fee],
  ] satisfies [string, Schemas["RentalFeeDto"]][]) {
    await load(page, `/financeiro/taxas-de-aluguel?ver=${view}`, [[/^finance\/rental-fees$/, { ...listed([shown]), ...waits }]]);
    await expect(page.getByText("IM-0042 · novembro de 2026")).toBeVisible();
    await expectNothingLost(page);
  }
  const similar_income = { id: id(80), amount: most, date: "2026-12-10", description: longText, count: 2, status: "settled" };
  await page.route("**/api/finance/rental-fees/*/confirmation", (route) =>
    route.fulfill({ status: 409, json: { error: { code: "similar_income", message: "Já existe.", field: null, similar_income } } }),
  );
  await button(page, /^Confirmar: /).click();
  await page.getByRole("dialog").getByLabel("Categoria").selectOption({ index: 1 });
  await expectNothingLost(page, submitOf(page));
  await submitOf(page).click();
  await expect(page.getByRole("group", { name: "Este dinheiro já está no livro?" })).toBeFocused();
  await expectNothingLost(page, button(page, "É outro dinheiro"));
});

test("large text loses nothing while the cell phone is changed", async ({ page }) => {
  await open(page, "/configuracoes/seguranca");
  // 0 is the widest digit: no number has less room.
  const pending: Schemas["PendingContactChangeDto"] = { address: "+5560900000000", resend_available_at: occurred_at };
  await page.route("**/api/contact-changes/phone", (route) => route.fulfill({ json: { data: pending } }));
  await openSecurityRow(page, "E-mail e celular");
  await button(page, "Alterar celular").click();
  await page.getByLabel("Novo celular com DDD").fill("62900000009");
  await page.getByLabel("Senha atual").fill("senha");
  await expectNothingLost(page, button(page, "Enviar código"));
  await button(page, "Enviar código").click();
  await expect(page.getByText("(60) 90000-0000")).toBeVisible();
  await expectNothingLost(page, button(page, "Confirmar"));
});

test("large text loses nothing while nobody knows whether the password was changed", async ({ page }) => {
  await open(page, "/configuracoes/seguranca");
  await page.route("**/api/password", (route) => route.abort("connectionreset"));
  await openSecurityRow(page, "Senha");
  await button(page, "Alterar senha").click();
  await page.getByLabel("Senha atual").fill("senha");
  await page.getByLabel("Nova senha").fill("senhalonga1!");
  await button(page, "Alterar senha").click();
  const doubt = page.getByText(/^Verifique sua conexão\. Não deu para confirmar se a senha foi alterada\./);
  await expect(doubt).toBeInViewport({ ratio: 0.99 });
  await expectNothingLost(page, button(page, "Alterar senha"));
});

test("large text loses nothing while the second step is turned on", async ({ page }) => {
  await open(page, "/configuracoes/seguranca");
  const secret = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";
  await page.route("**/api/two-factor", (route) =>
    route.request().method() === "GET"
      ? route.fallback()
      : route.fulfill({ json: { data: { secret, otpauth_uri: `otpauth://totp/Imobflix:ana%40exemplo.com?secret=${secret}&issuer=Imobflix` } } }),
  );
  await page.route("**/api/two-factor/confirm", (route) =>
    route.fulfill({ json: { data: { recovery_codes: Array.from({ length: 10 }, (_, index) => `a1b2-c3d4-e5f${index}`) } } }),
  );
  await openSecurityRow(page, "Verificação em duas etapas");
  await button(page, "Ativar").click();
  await page.getByLabel("Senha atual").fill("senha");
  await expectNothingLost(page, button(page, "Continuar"));
  await page.keyboard.press("Enter");
  await expect(step(page, /^Etapa 2/)).toBeFocused();
  await expectNothingLost(page, button(page, "Continuar"));
  await button(page, "Continuar").click();
  await expect(step(page, /^Etapa 3/)).toBeFocused();
  await expectNothingLost(page, button(page, "Ativar verificação"));
  await page.getByLabel("Código do aplicativo").fill("123 456");
  await page.keyboard.press("Enter");
  await expect(step(page, /^Etapa 4/)).toBeFocused();
  await expectNothingLost(page);
});

const chat = (more: Partial<Schemas["AssistantDto"]>): typeof answers => {
  const data: Schemas["AssistantDto"] = {
    status: "off",
    text_version: 1,
    accepted: false,
    can_manage: true,
    has_conversations: false,
    enabled_at: null,
    enabled_by_name: null,
    personal_books: null,
    used_percent: null,
    ...more,
  };
  const dates = { created_at: occurred_at, last_message_at: occurred_at };
  return [
    [/^assistant$/, { data }],
    [/^assistant\/conversations$/, listed([
      { id: id(120), status: "read_only", read_only_reason: "personal_book", ...dates },
      { id: id(121), status: "unavailable", read_only_reason: null, created_at: null, last_message_at: null },
    ] satisfies Schemas["ConversationDto"][])],
  ];
};

test("large text loses nothing in Ajuda com IA", async ({ page }) => {
  await open(page, "/configuracoes/ajuda-com-ia", chat({}));
  await expectNothingLost(page, button(page, "Ligar para a conta"));
});

test("large text loses nothing in the notice before the chat", async ({ page }) => {
  await open(page, "/agenda", chat({ status: "on" }));
  await button(page, "Ajuda com IA").click();
  await expect(step(page, "Antes de começar")).toBeFocused();
  await expectNothingLost(page, button(page, "Continuar"));
});

test("large text loses nothing in the chat and in its conversations", async ({ page }) => {
  await open(page, "/agenda", chat({ status: "on", accepted: true, has_conversations: true }));
  await button(page, "Ajuda com IA").click();
  await expect(page.getByText("Como posso ajudar?")).toBeVisible();
  await expectNothingLost(page);
  await button(page, "Conversas").click();
  await expect(step(page, "Suas conversas")).toBeFocused();
  await expectNothingLost(page);
});

const sent = (address: string): Schemas["ChannelStatusDto"] => ({
  state: "code_sent",
  address,
  code_expires_at: "2099-12-01T15:00:00Z",
  resend_available_at: null,
  resend_block: null,
});
const ofAccess: typeof answers = [
  [/^sign-ups$/, { data: { open: true } }],
  [/^terms$/, { data: { version: legalVersions[legalVersions.length - 1].number } }],
  [/^sign-ups\/current$/, {
    data: { email: sent(contact.email ?? ""), phone: sent("+5562999990000"), completed: false } satisfies Schemas["SignUpDto"],
  }],
];
const accessPages = {
  Entrar: "/entrar",
  "a verificação de Entrar": "/entrar/verificacao",
  "Recuperar senha": "/recuperar-senha",
  "Criar conta": "/cadastro",
  "a verificação de Criar conta": "/cadastro/verificacao",
  "os Termos de uso": "/termos",
  "uma versão dos Termos de uso": "/termos/0.1",
  "a Política de privacidade": "/privacidade",
  "um link de senha que não vale mais": "/redefinir-senha",
  "um convite que não vale mais": "/convite",
};
async function signOut(page: Page) {
  for (const address of ["me", "sessions/refresh", "opened-invitation"]) {
    await page.route(`**/api/${address}`, (route) =>
      route.fulfill({
        status: address === "opened-invitation" ? 404 : 401,
        json: { error: { code: "error", field: null, message: "Erro" } },
      }),
    );
  }
}
for (const [name, path] of Object.entries(accessPages)) {
  test(`large text loses nothing in ${name}`, async ({ page }) => {
    await signOut(page);
    await open(page, path, ofAccess);
    await expectNothingLost(page);
  });
}

test("large text loses nothing in Redefinir senha", async ({ page }) => {
  await signOut(page);
  await open(page, "/redefinir-senha#token=valido", ofAccess);
  await expect(page.getByLabel("Nova senha")).toBeEnabled();
  await expectNothingLost(page, button(page, "Salvar nova senha"));
  await page.route("**/api/password-resets", (route) => route.abort("connectionreset"));
  await page.getByLabel("Nova senha").fill("senhalonga1!");
  await button(page, "Salvar nova senha").click();
  await expect(page.getByText(/^Verifique sua conexão\. Não deu para confirmar se a senha foi alterada\./)).toBeInViewport({ ratio: 0.99 });
  await expectNothingLost(page, page.getByRole("link", { name: "Entrar", exact: true }));
});

const invitation: Schemas["OpenedInvitationDto"] = {
  id: id(130),
  kind: "member",
  workspace_name: `Corretora ${"Exemplo".repeat(8)}`,
  workspace_kind: "individual",
  role: "assistant",
  viewer: "signed_out",
};
const withoutAccount: Schemas["CurrentUserDto"] = { ...owner, workspace: null, workspaces: [] };

test("large text loses nothing in an invitation, before signing in", async ({ page }) => {
  await signOut(page);
  await open(page, "/convite", [[/^opened-invitation$/, { data: invitation }], ...ofAccess]);
  await expect(page.getByRole("link", { name: "Fazer cadastro" })).toBeVisible();
  await expectNothingLost(page);
});

for (const [viewer, name] of [["recipient", "Aceitar convite"], ["other_email", "Sair"]] as const) {
  test(`large text loses nothing in an invitation, signed in: ${name}`, async ({ page }) => {
    await open(page, "/convite", [
      [/^me$/, { data: withoutAccount }],
      [/^opened-invitation$/, { data: { ...invitation, viewer } satisfies Schemas["OpenedInvitationDto"] }],
      ...ofAccess,
    ]);
    await expectNothingLost(page, button(page, name));
  });
}

test("large text loses nothing in Falta só este passo", async ({ page }) => {
  await largeText(page);
  await page.route("**/api/me", (route) => route.fulfill({ json: { data: withoutAccount } }));
  await page.route("**/api/opened-invitation", (route) =>
    route.fulfill({ status: 404, json: { error: { code: "not_found", field: null, message: "Não encontrado" } } }),
  );
  await page.goto("/criar-conta");
  await expect(page.getByLabel("Nome da conta")).toHaveValue(owner.name);
  await expect(page.getByText(/^Recebeu um convite\? Antes de criar a conta/)).toBeVisible();
  await expectNothingLost(page, button(page, "Criar conta"));
});

const newTerms = { version: "1.1", effective_on: "2027-01-15", owns_an_account: true };
const ofTerms: typeof answers = [
  [/^me\/terms-acceptances$/, listed([
    { version: "0.1", accepted_at: "2026-12-21T15:00:00Z" },
  ] satisfies Schemas["TermsAcceptanceDto"][])],
  [/^assistant\/conversations$/, listed([])],
];

const outdatedUser: Schemas["CurrentUserDto"] = {
  ...owner,
  workspace: null,
  workspaces: undefined,
  pending_terms: { ...newTerms, outdated: true, active_workspace_id: owner.workspace?.id },
};
const toAnswer: [RegExp, unknown] = [/^me\/requests-to-answer$/, listed([
  {
    id: "pedido",
    kind: "erasure",
    recorded_on: "2027-01-10",
    answer_until: "2099-01-20",
    is_attached: false,
    customer_name: "Maximiliana Exemplo dos Santos",
    contest: { workspace_id: "outra-conta", account_name: "Imobiliária Exemplo de Nome Comprido", reason: "Pediu por telefone." },
  },
] satisfies Schemas["RequestToAnswerDto"][])];

test("large text loses nothing in the new terms", async ({ page }) => {
  await open(page, "/componentes/novos-termos", [[/^me$/, { data: outdatedUser }], toAnswer, ...ofTerms]);
  await expect(page.getByRole("link", { name: "Ver pedidos" })).toBeVisible();
  await expectNothingLost(page, button(page, "Aceitar e continuar"));
});

test("large text loses nothing in the requests to answer before the new terms", async ({ page }) => {
  await open(page, "/novos-termos/pedidos", [[/^me$/, { data: outdatedUser }], toAnswer]);
  await expectNothingLost(page, button(page, "Contestar: os dados de Maximiliana Exemplo dos Santos"));
});

test("large text loses nothing in Início when the terms change", async ({ page }) => {
  const user: Schemas["CurrentUserDto"] = { ...owner, pending_terms: { ...newTerms, outdated: false } };
  await open(page, "/", [[/^me$/, { data: user }], ...ofTerms]);
  await expect(page.getByRole("link", { name: "Ver o que mudou" })).toBeVisible();
  await expectNothingLost(page);
});

const inAgency = (role: Schemas["RoleDto"]): Schemas["CurrentUserDto"] => ({
  ...owner,
  departures_enabled: true,
  workspaces: owner.workspaces?.map((one) => ({ ...one, name: "Imobiliária Exemplo", kind: "agency", role })),
  workspace: owner.workspace && { ...owner.workspace, role },
});
const preview: Schemas["DeparturePreviewDto"] = {
  version: "marca",
  goes: { customers: 21, deals: 8 },
  held: { customers: 1, deals: 2 },
  stays: { customers: 5, deals: 0 },
  held_until: "2099-03-23",
  hold_days: 90,
  documents_kept_until: null,
  is_delivery_paused: false,
  properties: {
    goes: { data: [{ id: id(144), code: "IM-0007", title, city: "Goiânia", has_rental_in_force: true }], total: 130 },
    held: { data: [{ id: id(145), code: "IM-0003", title, city: "Goiânia", has_rental_in_force: true }], total: 1 },
    stays: { data: [{ id: id(146), code: "IM-0004", title, city: "Goiânia", has_rental_in_force: false }], total: 1 },
    removed: 2,
    leaves_private_notes: true,
  },
  attended_by_colleagues: 2,
  removed_customers: 1,
  held_deals: [
    {
      id: id(40),
      property_title: title,
      is_seen: true,
      contact: { id: id(30), name: longName },
      customer_is_mine: true,
      reasons: [{ reason: "proposal", recorded_on: "2026-12-10", ended_on: "2026-12-20", ended_as: "withdrawn" }],
    },
    {
      id: id(140),
      property_title: null,
      is_seen: false,
      contact: null,
      customer_is_mine: false,
      reasons: [{ reason: "documentation", recorded_on: "2026-12-11", ended_on: null, ended_as: null }],
    },
  ],
  held_customers: [{ id: id(30), name: longName, other_deals: [{ id: id(141), property_title: null }], other_deals_total: 1 }],
  held_customers_total: 1,
  contestable_deals: [
    { id: id(142), property_title: title, is_seen: true, contact: null, reason: "lost", happened_on: "2026-12-18" },
  ],
  contestable_total: 1,
  member: null,
  ownership_reviews: null,
};
const leaving = (role: Schemas["RoleDto"], own: Partial<Schemas["DeparturePreviewDto"]> = {}): typeof answers => [
  [/^me$/, { data: inAgency(role) }],
  [/^departure-preview$/, { data: { ...preview, ...own } }],
  [/^departure-preview\/customers$/, listed([
    { id: id(30), name: longName, deals: 2, closed_deals: [{ property_title: title, closed_on: "2026-11-05" }], closed_deals_total: 1 },
  ] satisfies Schemas["DepartureCustomerDto"][])],
  [/^departure-preview\/customers\/[^/]+$/, {
    data: {
      agency_copy_days: 30,
      goes: [
        { field: "rg", document: null, changed_on: "2026-12-15", is_my_value: true },
        { field: null, document: { id: id(143), name: `${"documento-".repeat(8)}.pdf`, kind: "identity" }, changed_on: null, is_my_value: true },
      ],
      stays: [{ field: "profession", document: null, reason: "recorded_by_the_agency" }],
      has_mixed_deal: true,
    } satisfies Schemas["DepartureCustomerDetailDto"],
  }],
  ...ofAgency,
];

async function openLists(page: Page) {
  const closed = page.getByRole("main").locator('button[aria-expanded="false"][aria-labelledby$="-summary"]');
  await expect(closed).not.toHaveCount(0);
  for (const line of (await closed.all()).reverse()) await line.click();
  await expect(closed).toHaveCount(0);
}

test("large text loses nothing while a person leaves the agency", async ({ page }) => {
  await open(page, "/configuracoes/membros/sair", leaving("admin"));
  await expectNothingLost(page);
  await openLists(page);
  await expect(button(page, /^Ver o que vai e o que fica de/)).toBeVisible();
  await expectNothingLost(page);
  await button(page, /^Ver o que vai e o que fica de/).click();
  await expect(page.getByRole("dialog").getByText(/^Pode haver outros dados que você não via/)).toBeVisible();
  await expectNothingLost(page);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await button(page, "Sair da imobiliária").click();
  await expect(page.getByLabel("Senha atual")).toBeVisible();
  await expectNothingLost(page, submitOf(page));
});

test("large text loses nothing while a person leaves the agency before the new terms", async ({ page }) => {
  const account = { id: owner.workspace!.id, name: `Imobiliária ${"Exemplo".repeat(8)}` };
  const pending_terms = { ...outdatedUser.pending_terms!, owns_an_account: false, agencies_to_leave: [account] };
  const user: [RegExp, unknown] = [/^me$/, { data: { ...outdatedUser, departures_enabled: true, pending_terms } }];
  await open(page, "/componentes/novos-termos", [user, toAnswer, ...ofTerms]);
  await expect(button(page, `Ver a saída de ${account.name}`)).toBeVisible();
  await expectNothingLost(page);
  await open(page, "/novos-termos/sair", [user, ...leaving("admin").slice(1)]);
  await expect(button(page, "Sair da imobiliária")).toBeVisible();
  await expectNothingLost(page);
});

test("large text loses nothing while the owner removes a person", async ({ page }) => {
  const own = { member: caio, ownership_reviews: { total: 3, repeated: 1 } };
  await open(page, `/configuracoes/membros/${caio.id}/remover`, leaving("owner", own));
  await expectNothingLost(page);
  await openLists(page);
  await expectNothingLost(page);
  await button(page, `Remover ${caio.name}`).click();
  await expect(page.getByLabel("Senha atual")).toBeVisible();
  await expectNothingLost(page, submitOf(page));
});

const left = { id: id(150), left_on: "2026-12-20", hold_days: 90, held_deals: 1 };
const mine: Schemas["MyDepartureDto"] = {
  ...left,
  agency_name: longName,
  was_removed: false,
  commissions_to_answer: 1,
  without_commission: 0,
  open_requests: 2,
  requests_until: "2099-01-02",
  customers_arrived: 0,
  customers_waiting: 0,
  documents_erased_customers: 0,
  documents_until_customers: 0,
  properties_arrived: 0,
  properties_total: 2,
  is_delivery_paused: false,
  is_late: false,
};
const theirs: Schemas["MemberDepartureDto"] = {
  ...left,
  member_name: caio.name,
  was_removed: true,
  ended_by_name: ana.name,
  without_commission: 1,
  contests_to_answer: 1,
  deals_to_answer: 1,
};
const heldDeal: Schemas["SettledDealDto"] = {
  deal_id: id(40),
  property_title: title,
  customer_name: "Bia I.",
  is_seen: true,
  has_left: false,
  takes_commission: true,
  hold: { state: "in_progress", until: "2099-03-20", ended_on: null, reasons: ["proposal"] },
  in_agency: { can_open: true, has_assignee: false, waits_for_agency: false },
  commission: { id: id(151), value: { amount_cents: most }, recorded_on: "2026-12-21", answer: null, answered_on: null },
  contest: null,
  contestable: null,
};
const lostDeal: Schemas["SettledDealDto"] = {
  ...heldDeal,
  deal_id: id(142),
  customer_name: "Davi M.",
  takes_commission: false,
  hold: null,
  commission: null,
  contestable: { reason: "lost", on: "2026-12-10" },
};
const contest = { contested_on: "2026-12-22", reason, asked: null, answer: null, answered_on: null };
const asked: Schemas["CustomerRequestDto"] = {
  id: id(152),
  kind: "erasure",
  customer_name: "Bia I.",
  note: null,
  recorded_on: "2026-12-21",
  answer_until: "2099-01-02",
  has_arrived: false,
  arrived_contact_id: null,
  answer: null,
  answered_on: null,
  contest_reason: null,
  block: null,
  document_kind: null,
  is_held: false,
  was_removed: false,
  was_applied: false,
  is_attached: false,
  contested_before: true,
  has_own_erasure_request: false,
  waits_for_rental: false,
};
const passedOn: Schemas["BrokerRequestDto"] = {
  id: id(153),
  departure_id: left.id,
  broker_name: caio.name,
  left_on: left.left_on,
  contact_id: id(30),
  recorded_on: "2026-12-21",
  is_copy_erased: false,
  waits_for_property_copy: false,
  customer_name: "Bia I.",
  place: "left",
  kind: "erasure",
  is_late: true,
};
const itemsOfErasure: Schemas["ErasureItemsDto"] = {
  properties: [{ id: id(144), code: "IM-0007", title, is_removed: false, has_left: false, has_other_owners: false }],
  erased_property_authorizations: [
    { property_id: id(144), code: "IM-0007", is_removed: false, has_left: false, count: 2, signed_files: 1, ids: [id(147), id(148)] },
  ],
  erased_rental_files: [],
  leaving_units: [],
  kept_property_authorizations: [],
  kept_property_files: [],
  kept_property_photos: [],
};
const departed: Schemas["DepartedPropertyDto"][] = [
  { code: "IM-0007", has_left: true },
  { code: "IM-0003", has_left: false },
];
const ofDepartures: typeof answers = [
  [/^me$/, { data: inAgency("owner") }],
  [/^departures$/, listed([mine])],
  [/^departures\/[^/]+$/, { data: mine, deals: [heldDeal, lostDeal], properties: departed.map((one) => ({ ...one, arrived_as: null })) }],
  [/^departures\/[^/]+\/requests$/, {
    data: [
      asked,
      { ...asked, id: id(154), kind: "correction", customer_name: "Davi M.", answer_until: null, note: reason },
    ] satisfies Schemas["CustomerRequestDto"][],
  }],
  [/^member-departures$/, listed([theirs])],
  [/^member-departures\/erasures-to-confirm$/, {
    data: [
      { contact_id: id(30), customer_name: longName, departure_id: left.id, broker_name: caio.name, left_on: left.left_on },
      { contact_id: id(31), customer_name: null, departure_id: left.id, broker_name: caio.name, left_on: left.left_on },
    ] satisfies Schemas["ErasureToConfirmDto"][],
    waits_for_property_copy: [
      { contact_id: id(32), customer_name: longName, departure_id: left.id, broker_name: caio.name, left_on: left.left_on },
    ] satisfies Schemas["ErasureToConfirmDto"][],
  }],
  [/^contacts\/[^/]+\/erasure-items$/, { data: itemsOfErasure }],
  [/^member-departures\/[^/]+$/, { data: theirs, deals: [{ ...heldDeal, contest }, { ...lostDeal, contest }], properties: departed }],
  [/^broker-requests$/, {
    data: [
      passedOn,
      { ...passedOn, id: id(155), customer_name: "Davi M.", place: "held", kind: "correction", note: reason, is_late: false },
    ] satisfies Schemas["BrokerRequestDto"][],
  }],
  ...ofAgency,
];
const myDeparture = `/configuracoes/seguranca/saidas/${left.id}`;
const theirDeparture = `/configuracoes/membros/saidas/${left.id}`;
const departurePages = {
  "as suas saídas": "/configuracoes/seguranca/saidas",
  "uma saída sua": myDeparture,
  "Quem saiu": "/configuracoes/membros/saidas",
  "a saída de uma pessoa": theirDeparture,
};
for (const [name, path] of Object.entries(departurePages)) {
  test(`large text loses nothing in ${name}`, async ({ page }) => {
    await open(page, path, ofDepartures);
    await expectNothingLost(page);
    // The lines of what is over or seldom needed, of the two pages of the agency.
    const closed = page.getByRole("main").locator('button[aria-expanded="false"][aria-labelledby$="-summary"]');
    if (path.startsWith("/configuracoes/membros")) await expect(closed).not.toHaveCount(0);
    for (const line of (await closed.all()).reverse()) await line.click();
    await expect(closed).toHaveCount(0);
    await expectNothingLost(page);
  });
}

const departureSheets: [string, RegExp][] = [
  [myDeparture, /^Contestar e pedir comissão/],
  [myDeparture, /^Apagar dados: os dados de Bia/],
  [theirDeparture, /^Alterar comissão/],
  ["/configuracoes/membros/saidas", /^Apagar dados: pedido de Bia/],
  ["/configuracoes/membros/saidas", /^Conferir: um cliente/],
];
for (const [path, name] of departureSheets) {
  test(`large text loses nothing in the sheet of ${name.source} in ${path}`, async ({ page }) => {
    await open(page, path, ofDepartures);
    await button(page, name).click();
    await expect(submitOf(page)).toBeEnabled();
    await expectNothingLost(page, submitOf(page));
  });
}

test("large text loses nothing in what waits for an individual account, and in what arrived in it", async ({ page }) => {
  const reads = (departure: Schemas["MyDepartureDto"], rows: Schemas["MyDepartedPropertyDto"][]): typeof answers => [
    [/^departures$/, listed([departure])],
    [/^departures\/[^/]+$/, { data: departure, deals: [heldDeal], properties: rows }],
    ...ofDepartures,
  ];
  const rows = departed.map((one) => ({ ...one, arrived_as: null }));
  const waiting = { ...mine, customers_waiting: 12, documents_until: "2099-03-20", documents_until_customers: 5, is_late: true };
  await open(page, "/", reads(waiting, rows));
  await expect(page.getByText(/^12 clientes e 2 imóveis esperam por você\./)).toBeVisible();
  await expectNothingLost(page);
  await page.goto(myDeparture);
  await expect(page.getByRole("link", { name: "Criar conta individual" })).toBeVisible();
  await expectNothingLost(page);

  const arrived = { ...mine, customers_arrived: 12, properties_arrived: 1 };
  const [first, second] = rows;
  // The last answers count: the individual account is the one of the other scenes.
  await open(page, myDeparture, [
    [/^me$/, { data: { ...owner, departures_enabled: true } }],
    ...reads(arrived, [{ ...first!, arrived_as: { property_id: id(149), code: "IM-0001" } }, second!]),
  ]);
  await expect(page.getByRole("link", { name: "IM-0001" })).toBeVisible();
  await expectNothingLost(page);
});

// The full account again, with the common text, at the sizes that no other scene opens.
for (const size of middleSizes) {
  test(`the pages of every day and their forms are in place at ${size.width}x${size.height}`, async ({ page }) => {
    test.slow();
    await page.setViewportSize(size);
    for (const name of ["Início", "Clientes", "Negócios em quadro", "Negócios em lista", "Visão geral", "Lançamentos"] as const) {
      await test.step(name, async () => {
        await load(page, pages[name]);
        await expectInPlace(page);
      });
    }
    await button(page, "Novo lançamento").click();
    await expectInPlace(page, submitOf(page));
    await load(page, pages.Clientes);
    await button(page, "Novo cliente").click();
    await expectInPlace(page, submitOf(page));
    await page.goto(pages.Configurações);
    await expectWholeMenu(page);
  });
}

test.describe("the record of a customer at 320 px with large text", () => {
  test("starts with the number and the link to write, and loses nothing closed or open", async ({ page }) => {
    await open(page, pages["a ficha do cliente"]);
    const main = page.getByRole("main");
    const write = main.getByRole("link", { name: `Escrever no WhatsApp: ${longName} (abre em nova aba)`, exact: true });
    const call = main.getByRole("link", { name: `Ligar: ${longName}`, exact: true });
    for (const [link, address] of [[write, "https://wa.me/5562999990000"], [call, "tel:+5562999990000"]] as const) {
      await expect(link).toHaveAttribute("href", address);
      expect((await link.boundingBox())!.height).toBeGreaterThanOrEqual(44);
    }
    const deal = main.getByRole("link", { name: "Novo negócio", exact: true }).first();
    expect((await write.boundingBox())!.y).toBeLessThan((await deal.boundingBox())!.y);
    await expectNothingLost(page);
    await expectAccessible(page, 320);
    await openAll(page);
    await expectNothingLost(page);
    await expectAccessible(page, 320);
  });
});

test.describe("the record of a deal at 320 px with large text", () => {
  test("starts with the number and the link to write, and loses nothing closed or open", async ({ page }) => {
    await open(page, pages["a ficha do negócio"]);
    const write = page.getByRole("main").getByRole("link", { name: `Escrever no WhatsApp: ${longName} (abre em nova aba)`, exact: true });
    const rows = page.getByRole("button", { name: "Abrir tudo", exact: true });
    expect((await write.boundingBox())!.y).toBeLessThan((await rows.boundingBox())!.y);
    await expectNothingLost(page);
    await expectAccessible(page, 320);
    await openAll(page);
    await expectNothingLost(page);
    await expectAccessible(page, 320);
  });
});
