import { randomUUID } from "node:crypto";
import type { BrowserContext, Page } from "@playwright/test";
import { newCpf, webUrl } from "./stack";
import { address, button, call, expect, get, newPhone, region, send, shownAccount, type Schemas } from "./test";

export type Book = { id: string; name: string; category: (name: string) => string };
type Entry = Schemas["EntryDto"];

export const dialog = (page: Page, name: string) => page.getByRole("dialog", { name, exact: true });
export const place = (path: string, book: Book, search: Record<string, string> = {}) =>
  `/financeiro${path}?${new URLSearchParams({ livro: book.id, ...search })}`;
export const october = { ano: "2026", mes: "10" };

export async function readBook(context: BrowserContext, { id, name }: Schemas["BookDto"]): Promise<Book> {
  const { categories } = await get<Schemas["CatalogDto"]>(context, `/finance/books/${id}/catalog`);
  return {
    id,
    name,
    category: (wanted) => {
      const found = categories.find((category) => category.name === wanted);
      if (!found) throw new Error(`no category ${wanted} in ${name}`);
      return found.id;
    },
  };
}

export async function createBook(context: BrowserContext, name: string, kind: Schemas["BookKindDto"]) {
  const book = await send<Schemas["BookDto"]>(context, "POST", "/finance/books", { action_id: randomUUID(), name, kind });
  return readBook(context, book);
}

export async function createEntry(
  context: BrowserContext,
  book: Book,
  { category, ...entry }: { category: string; date: string; amount: number; description: string } & Partial<Schemas["RegisterEntryBody"]>,
) {
  const [created] = await send<Entry[]>(context, "POST", `/finance/books/${book.id}/entries`, {
    action_id: randomUUID(),
    payment_method: "pix",
    status: "settled",
    frequency: "once",
    ...entry,
    category: book.category(category),
  });
  return created;
}

type NewEntry = { type?: string; amount: string; description: string; category: string; date: string; source?: string; installments?: string };

export async function addEntry(page: Page, { type, amount, description, category, date, source, installments }: NewEntry) {
  await button(page, "Novo lançamento").first().click();
  const form = dialog(page, "Novo lançamento");
  if (type) await form.getByRole("radio", { name: type, exact: true }).click();
  await form.getByLabel("Valor em reais").fill(amount);
  await form.getByLabel("Descrição").fill(description);
  await form.getByLabel("Categoria", { exact: true }).selectOption(category);
  await form.getByLabel("Data", { exact: true }).fill(date);
  if (source) await form.getByLabel("Conta ou cartão").selectOption(source);
  if (installments) {
    await form.getByRole("button", { name: /^Mais detalhes/ }).click();
    await form.getByRole("checkbox", { name: "Parcelar" }).click();
    await form.getByLabel("Número de parcelas").fill(installments);
  }
  await form.getByRole("button", { name: "Salvar", exact: true }).click();
  await expect(form).toHaveCount(0);
  await expect(button(page, new RegExp(`^${description}`)).first()).toBeVisible();
}

/** Each line of a statement of the summary, [total, settled], as the screen shows it. */
export async function statement(page: Page, title: string) {
  const closed = region(page, title).getByRole("button", { expanded: false });
  if (await closed.count()) await closed.first().click();
  const texts = await region(page, title).getByRole("link").allTextContents();
  const lines: Record<string, [string, string]> = {};
  const [still] = await region(page, title).getByText(/^Sem movimento: /).allTextContents();
  for (const label of still?.replace(/^Sem movimento: |\.$/g, "").split(", ") ?? []) lines[label] = ["0,00", "0,00"];
  for (const text of texts) {
    const found = /^(.+), (total|efetivado), \S?(mais |menos )?R\$\s([\d.,]+), ver/.exec(text);
    if (!found) continue;
    const [, label, part, sign, amount] = found;
    lines[label] ??= ["", ""];
    lines[label][part === "total" ? 0 : 1] = `${sign === "menos " ? "-" : ""}${amount}`;
  }
  return lines;
}

export const expectStatement = (page: Page, title: string, lines: Record<string, [string, string]>) =>
  expect.poll(() => statement(page, title), { message: title }).toEqual(lines);

/** A deal with everything a closing needs, except the fee. */
export async function readyDeal(context: BrowserContext) {
  const person = { document: { type: "cpf", value: newCpf() }, rg: "1234567", ...address };
  const contact = await send<Schemas["ContactDto"]>(context, "POST", "/contacts", {
    name: "Bia Inventada",
    whatsapp: newPhone(),
    ...person,
  });
  return send<{ id: string }>(context, "POST", "/deals", {
    contact_id: contact.id,
    intent: "buy",
    property_title: "Casa Inventada",
    value_cents: 40_000_000,
  });
}

export const commissions = (context: BrowserContext, view: string) =>
  get<Schemas["CommissionDto"][]>(context, `/finance/commissions?view=${view}`);

/** Closes a new deal through the API and waits for its commission. */
export async function closedDeal(context: BrowserContext, fee: number) {
  const { id } = await readyDeal(context);
  const { version } = await get<Schemas["DealDto"]>(context, `/deals/${id}`);
  await send(context, "POST", `/deals/${id}/close`, {
    version,
    property_title: "Casa Inventada",
    sale_value_cents: 40_000_000,
    fee: { amount_cents: fee },
    closed_on: "2026-11-20",
  });
  await expect.poll(() => commissions(context, "to_review"), { timeout: 30_000 }).toHaveLength(1);
  return id;
}

export const upload = async (context: BrowserContext, book: string, account: string, content: string) =>
  context.request.post(`${webUrl}/api/finance/books/${book}/statement-imports?account=${account}`, {
    headers: { Origin: webUrl, "Content-Type": "application/octet-stream", ...(await shownAccount(context)) },
    data: Buffer.from(content),
  });

/** One record of each kind in the company book, and a transfer to the personal one. */
export async function fill(context: BrowserContext) {
  const company = await createBook(context, "Empresa da Ana", "business");
  const personal = await createBook(context, "Pessoal da Ana", "personal");
  const [me] = await get<Schemas["MemberDto"][]>(context, "/members");
  const at = `/finance/books/${company.id}`;
  const create = async (path: string, body: object) =>
    (await send<{ id: string }>(context, "POST", `${at}/${path}`, { action_id: randomUUID(), ...body })).id;
  const account = await create("accounts", { name: "Conta da Ana" });
  const savings = await create("accounts", { name: "Poupança da Ana" });
  await send(context, "PUT", `${at}/accounts/${account}/balances/2026-09-30`, { amount: 100, version: null });
  const ids = {
    "account-moves": await create("account-moves", { sender: account, receiver: savings, date: "2026-10-01", amount: 1 }),
    accounts: account,
    cards: await create("cards", { name: "Cartão da Ana", limit: 100_000, closing_day: 5, due_day: 12 }),
    assets: await create("assets", { name: "Sala da Ana", kind: "property", value: 100, valued_on: "2026-10-01", note: null }),
    loans: await create("loans", { name: "Empréstimo da Ana", installment: 100, total_installments: 3, paid_installments: 0, next_due_on: "2026-10-01", monthly_rate: null }),
    "card-debts": await create("card-debts", { name: "Dívida da Ana", balance: 100, monthly_rate: "1", monthly_payment: 100, card: null }),
    charges: await create("charges", {
      name: "Cobrança da Ana", payment_method: "pix", amount: 100, frequency: "monthly", due_day: 10, notice_day: 5,
      category: company.category("Marketing"), responsible: me.id, notify: true, paid_until: "2026-09-10",
    }),
    categories: company.category("Marketing"),
    subcategories: await create("subcategories", { name: "Anúncios da Ana" }),
    commissions: await closedDeal(context, 1_000_000).then(async () => (await commissions(context, "to_review"))[0].id),
    budgets: await create("budgets", { category: company.category("Marketing"), year: 2026, month: 10, amount: 100 }),
  };
  await createEntry(context, company, { category: "Marketing", date: "2026-10-01", amount: 100, description: "Gasto da Ana" });
  const purchase = await createEntry(context, company, {
    category: "Marketing",
    date: "2026-10-01",
    amount: 100,
    description: "Compra da Ana",
    payment_method: "credit_card",
    status: "pending",
    card: ids.cards,
  });
  await send(context, "POST", `/finance/books/${personal.id}/charges`, {
    action_id: randomUUID(), name: "Cobrança secreta da Ana", payment_method: "pix", amount: 100, frequency: "monthly", due_day: 10,
    notice_day: 5, category: personal.category("Essencial"), responsible: me.id, notify: true, paid_until: "2026-09-10",
  });
  await send(context, "POST", `${at}/charges/${ids.charges}/payments`, { due_date: "2026-10-10", date: "2026-10-10", amount: 100 });
  const { body: paid } = await call<Schemas["ChargeWithPaymentsResponse"]>(context, "GET", `${at}/charges/${ids.charges}`);
  const payments = {
    charges: paid.payments[0].id,
    cards: await create(`cards/${ids.cards}/invoices/2026-10-05/payments`, { total: 100, account, date: "2026-10-12" }),
    loans: await send(context, "POST", `${at}/loans/${ids.loans}/payments`, {
      number: 1,
      amount: 100,
      date: "2026-10-01",
      category: company.category("Marketing"),
    }).then(async () => (await get<{ id: string }[]>(context, `${at}/loans/${ids.loans}/payments`))[0].id),
  };
  const line = "<STMTTRN><TRNTYPE>OTHER<DTPOSTED>20261020<TRNAMT>-1.00<FITID>A1<MEMO>Extrato da Ana</STMTTRN>";
  const file = await upload(context, company.id, account, `<OFX><BANKTRANLIST>${line}</BANKTRANLIST></OFX>`);
  expect(file.status(), await file.text()).toBe(201);
  const { data: preview } = (await file.json()) as Schemas["RegisteredStatementResponse"];
  await send(context, "POST", "/finance/transfers", {
    action_id: randomUUID(),
    date: "2026-10-02",
    amount: 5_000,
    status: "settled",
    description: "Retirada secreta da Ana",
    sender: { book: company.id, category: company.category("Retiradas dos sócios") },
    receiver: { book: personal.id, category: personal.category("Outras receitas") },
  });
  const [received] = await get<Schemas["EntryDto"][]>(context, `/finance/books/${personal.id}/entries?year=2026`);
  const records: Record<string, string> = { ...ids, entries: purchase.id, "statement-imports": preview.import!.id, transfers: received.transfer_id! };
  return { company, personal, account, me, received, payments: payments as Record<string, string>, ids: records };
}
