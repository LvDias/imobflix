import type { Page } from "@playwright/test";
import { businessDate } from "../components/shared/business-date";
import { savedProfile } from "../features/profile/components/test-support";
import type { components } from "../lib/api/schema";
import { legalVersion } from "../lib/legal";
import { expectNothingLost, largeText } from "./large-text";
import { asAgency, expect, owner, test } from "./test";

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
  { id: id(62), email: "davi@exemplo.com", role: "finance", expires_at: "2026-12-01T15:00:00Z", is_expired: true },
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
  status: "to_review",
  deal: { id: id(40), property_title: title, buyer_name: longName },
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
  [/^deals$/, listed(cards)],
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
async function open(page: Page, path: string, own: typeof answers = []) {
  const unknown: string[] = [];
  await page.route("**/api/**", (route) => {
    const request = route.request();
    const address = new URL(request.url()).pathname.replace("/api/", "");
    const found = [...own, ...answers].find(([pattern]) => pattern.test(address));
    if (found && request.method() === "GET") return route.fulfill({ json: found[1] });
    if (/^(me|finance\/books|assistant|me\/rule-acceptances|sessions\/refresh|opened-invitation)$/.test(address)) return route.fallback();
    unknown.push(`${request.method()} ${address}`);
    return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } });
  });
  await largeText(page);
  await page.goto(path);
  await expect(page.locator("h1").filter({ visible: true })).toBeVisible();
  await page.waitForLoadState("networkidle");
  await expect(page.locator("main [aria-busy=true]").filter({ visible: true })).toHaveCount(0);
  expect.soft(unknown).toEqual([]);
}

const pages = {
  Início: "/",
  Agenda: "/agenda",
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

// The page, the button and the name of the sheet.
const sheets: [string, string, string | RegExp][] = [
  ["/clientes", "Novo cliente", "Novo cliente"],
  ["/clientes", "Filtros", "Filtros"],
  ["/negocios", "Novo negócio", "Novo negócio"],
  ["/negocios", "Filtros", "Filtros"],
  ["/financeiro/lancamentos?livro=empresa&ano=2026&mes=12", "Novo lançamento", "Novo lançamento"],
  ["/financeiro/lancamentos?livro=empresa&ano=2026&mes=12", "Filtros", "Filtros"],
  ["/financeiro/avisos?livro=empresa", "Nova cobrança", "Nova cobrança"],
  ["/financeiro/dividas?livro=empresa", "Nova dívida", /./],
  ["/configuracoes/membros", "Convidar pessoa", "Convidar pessoa"],
  ["/configuracoes/funil", "Nova etiqueta", "Nova etiqueta"],
  ["/configuracoes/formularios", "Novo formulário", /./],
];

for (const [path, button, name] of sheets) {
  test(`large text loses nothing in the sheet ${button} of ${path.split("?")[0]}`, async ({ page }) => {
    await open(page, path);
    await page.getByRole("button", { name: button, exact: true }).first().click();
    const sheet = page.getByRole("dialog", { name });
    await expect(sheet).toBeVisible();
    const save = sheet.locator("[data-slot=form-sheet-footer] button[type=submit]");
    // The filters of Clientes and Negócios apply at once, and have no footer.
    await expectNothingLost(page, (await save.count()) > 0 ? save : sheet.getByRole("button", { name: "Ver resultados" }));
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
};
const ofPrivacy: typeof answers = [
  [/^contacts$/, listed([contact, other])],
  [/^contacts\/removed$/, listed([
    { id: id(30), name: longName, whatsapp_last_digits: "0000", removed_at: occurred_at, takes_a_request: true, has_open_request: true },
    { id: id(32), name: "Davi Modelo", whatsapp_last_digits: null, removed_at: occurred_at, takes_a_request: true, has_open_request: false },
    { id: id(33), name: "Caio Exemplo", whatsapp_last_digits: "0001", removed_at: occurred_at, takes_a_request: false, has_open_request: false },
  ] satisfies Schemas["RemovedContactDto"][])],
  [new RegExp(`^contacts/${other.id}$`), { data: other }],
  [/\/merge-comparison$/, { data: { different: [] } }],
  [/\/anonymize$/, {
    data: {
      rentals: [],
      erased_rental_files: [],
      deals_with_other_people: [
        { id: id(40), property_title: title, is_removed: false },
        { id: id(44), property_title: title, is_removed: true },
      ],
      properties: [],
      kept_property_files: [],
      kept_property_photos: [],
      erased_property_authorizations: [],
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

const submitOf = (page: Page) => page.getByRole("dialog").locator("[data-slot=form-sheet-footer] button[type=submit]");
const button = (page: Page, name: string | RegExp) =>
  page.getByRole("button", { name, exact: true }).filter({ visible: true }).first();
const step = (page: Page, name: string | RegExp) => page.getByRole("heading", { name });

// The page, the button that opens the sheet, and what the page reads besides.
const flows: [string, string | RegExp, typeof answers][] = [
  [`/clientes/${id(30)}`, "Exportar dados", ofPrivacy],
  [`/clientes/${id(30)}`, "Anonimizar", ofPrivacy],
  [`/negocios/${id(40)}`, "Fechar negócio", []],
  [`/negocios/${id(40)}`, "Marcar como perdido", []],
  ["/financeiro/comissoes", /^Revisar /, []],
  [`/financeiro/cartoes?livro=empresa&cartao=${id(72)}&fatura=2026-01-05`, "Registrar pagamento", []],
];
for (const [path, name, own] of flows) {
  test(`large text loses nothing in the sheet of ${name}`, async ({ page }) => {
    await open(page, path, own);
    await button(page, name).click();
    await expect(submitOf(page)).toBeEnabled();
    await expectNothingLost(page, submitOf(page));
  });
}

test("large text loses nothing while two records are merged", async ({ page }) => {
  await open(page, `/clientes/${id(30)}`, ofPrivacy);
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
  await open(page, "/financeiro/importar?livro=empresa");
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
    line(2, { situation: "similar", similar: { id: id(80), date: "2026-12-09", description: longText, amount: most } }),
    line(3, { situation: "already_imported" }),
    line(4, { situation: "error", date: null, amount: null, direction: null, reason: "Data inválida: 31/02/2026" }),
  ];
  const statement = { id: id(110), format: "ofx", account, expires_at: "2099-12-24T12:00:00Z", lines };
  await page.route(/\/statement-imports(\/.*)?(\?.*)?$/, (route) => {
    if (route.request().url().includes("/confirmation")) {
      return route.fulfill({ json: { data: { entries: 1, newest_on: "2026-12-10" } } });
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
  await expectNothingLost(page, button(page, "Importar 1 lançamento"));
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
  [/^terms$/, { data: { version: legalVersion.number } }],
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
  "a Política de privacidade": "/privacidade",
};
for (const [name, path] of Object.entries(accessPages)) {
  test(`large text loses nothing in ${name}`, async ({ page }) => {
    for (const address of ["me", "sessions/refresh", "opened-invitation"]) {
      await page.route(`**/api/${address}`, (route) =>
        route.fulfill({
          status: address === "opened-invitation" ? 404 : 401,
          json: { error: { code: "error", field: null, message: "Erro" } },
        }),
      );
    }
    await open(page, path, ofAccess);
    await expectNothingLost(page);
  });
}
