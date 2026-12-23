import { randomUUID } from "node:crypto";
import type { BrowserContext, Page } from "@playwright/test";
import { newCpf } from "./stack";
import { address, expect, get, newPhone, region, send, type Schemas } from "./test";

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

/** Each line of a statement of the summary, [total, settled], as the screen shows it. */
export async function statement(page: Page, title: string) {
  const texts = await region(page, title).getByRole("link").allTextContents();
  const lines: Record<string, [string, string]> = {};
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

/** One record of each kind in the company book, and a transfer to the personal one. */
export async function fill(context: BrowserContext) {
  const company = await createBook(context, "Empresa da Ana", "business");
  const personal = await createBook(context, "Pessoal da Ana", "personal");
  const [me] = await get<Schemas["MemberDto"][]>(context, "/members");
  const at = `/finance/books/${company.id}`;
  const create = async (path: string, body: object) =>
    (await send<{ id: string }>(context, "POST", `${at}/${path}`, { action_id: randomUUID(), ...body })).id;
  const account = await create("accounts", { name: "Conta da Ana" });
  const ids = {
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
    entries: (await createEntry(context, company, { category: "Marketing", date: "2026-10-01", amount: 100, description: "Gasto da Ana" })).id,
    commissions: await closedDeal(context, 1_000_000).then(async () => (await commissions(context, "to_review"))[0].id),
  };
  await create("budgets", { category: company.category("Marketing"), year: 2026, month: 10, amount: 100 });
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
  return { company, personal, account, me, ids: { ...ids, transfers: received.transfer_id! } as Record<string, string> };
}
