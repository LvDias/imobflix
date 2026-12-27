import { randomUUID } from "node:crypto";
import type { BrowserContext } from "@playwright/test";
import openapi from "../openapi.json" with { type: "json" };
import { createBook, createEntry, dialog, fill, october, place, readBook, statement, upload, type Book } from "./finance";
import { button, call, expect, get, joinAccount, signUpOwner, test, type Schemas } from "./test";

type Schema = {
  $ref?: string;
  type?: string | string[];
  format?: string;
  enum?: string[];
  minimum?: number;
  example?: unknown;
  properties?: Record<string, Schema>;
  required?: string[];
  items?: Schema;
  allOf?: Schema[];
};
type Operation = {
  parameters?: { name: string; in: string; required?: boolean; schema: Schema }[];
  requestBody?: { content: Record<string, { schema: Schema }> };
};
type Values = Record<string, unknown>;

/** The smallest body the contract accepts, with the given value wherever a field has that name. */
function sample(schema: Schema, values: Values): unknown {
  if (schema.$ref) return sample((openapi.components.schemas as unknown as Record<string, Schema>)[schema.$ref.split("/").at(-1)!], values);
  if (schema.allOf) return Object.assign({}, ...schema.allOf.map((part) => sample(part, values)));
  if (schema.properties) {
    return Object.fromEntries(
      (schema.required ?? []).map((name) => {
        const field = schema.properties![name];
        return [name, Array.isArray(field.type) ? null : (values[name] ?? sample(field, values))];
      }),
    );
  }
  if (schema.enum) return schema.enum[0];
  if (schema.type === "array") return [];
  if (schema.type === "integer") return Math.max(schema.minimum ?? 1, 1);
  if (schema.type === "boolean") return true;
  if (schema.format === "uuid") return randomUUID();
  if (schema.format === "date") return "2026-10-05";
  return schema.example ?? (schema.type === "string" ? "1" : null);
}

/** Every route of finance in the contract, with a body and a query it accepts. The upload is tried apart. */
function routes(given: Values) {
  const values: Values = { year: 2026, month: 10, ...given };
  return Object.entries(openapi.paths).flatMap(([path, methods]) => {
    if (!path.startsWith("/api/finance/")) return [];
    return Object.entries(methods as Record<string, Operation>).flatMap(([method, { parameters = [], requestBody }]) => {
      const body = requestBody && Object.values(requestBody.content)[0].schema;
      if (requestBody && !("application/json" in requestBody.content)) return [];
      const required = parameters.filter((parameter) => parameter.required);
      const valueOf = ({ name, schema }: (typeof required)[number]) => String(values[name] ?? sample(schema, values));
      let address = path.replace("/api", "");
      const query = new URLSearchParams();
      for (const parameter of required) {
        if (parameter.in === "path") address = address.replace(`{${parameter.name}}`, valueOf(parameter));
        else query.set(parameter.name, valueOf(parameter));
      }
      // The contract cannot say that a confirmation needs either these two or the list of installments.
      const plan = path.endsWith("/confirmation") ? { date: "2026-10-05", installments: 1 } : {};
      // Nor that the share of a partner is either a percentage or an amount.
      const share = path.endsWith("/partner") ? { percentage: "30" } : {};
      const filled = body && { ...(sample(body, values) as Values), ...plan, ...share };
      return [{ method: method.toUpperCase(), template: path, path: `${address}?${query}`, body: filled }];
    });
  });
}

/** What each route answers, apart from what was expected of it. */
async function unexpected(context: BrowserContext, tried: ReturnType<typeof routes>, status: number) {
  const answers = [];
  for (const { method, path, body } of tried) {
    const answer = await call(context, method, path, body);
    if (answer.status !== status) answers.push(`${method} ${path} ${answer.status} ${JSON.stringify(answer.body)}`);
  }
  return answers;
}

async function snapshot(context: BrowserContext, books: Book[], shared = ["/finance/books", "/finance/commissions?view=to_review", "/finance/charge-notices"]) {
  const paths = books.flatMap(({ id }) =>
    [
      "account-balances", "account-moves", "catalog", "assets", "card-debts", "cards", "charges", "loans", "net-worth", "opening-balances", "reserve",
      "budgets?year=2026&month=10", "cash-flow?year=2026", "entries?year=2026&per_page=100", "summary?year=2026&month=10",
    ].map((path) => `/finance/books/${id}/${path}`),
  );
  const seen: Record<string, unknown> = {};
  for (const path of [...shared, ...paths]) {
    seen[path] = await get(context, path);
  }
  return seen;
}

const withRecord = (ids: Record<string, string>, payments: Record<string, string>, values: Values) =>
  Object.entries(ids).flatMap(([kind, id]) =>
    routes({ ...values, id, ...(payments[kind] && { payment_id: payments[kind] }) }).filter(({ template }) => template.includes(`/${kind}/{id}`)),
  );

test("another account reads, changes and names nothing of the finances of this one", async ({ context, newContext }) => {
  test.setTimeout(180_000);
  await signUpOwner(context, "Ana");
  const { company, personal, account, me, payments, ids } = await fill(context);
  const before = await snapshot(context, [company, personal]);

  const stranger = await newContext();
  await signUpOwner(stranger, "Bruno");
  const own = await createBook(stranger, "Empresa do Bruno", "business");
  const [bruno] = await get<Schemas["MemberDto"][]>(stranger, "/members");

  const inBook = { book_id: company.id, company_book: company.id, personal_book: personal.id, book: company.id };
  const inHers = routes(inBook).filter(({ path, body }) => `${path}${JSON.stringify(body)}`.includes(company.id));
  expect(inHers.length).toBeGreaterThan(50);
  expect(await unexpected(stranger, inHers, 404)).toEqual([]);
  expect((await upload(stranger, company.id, account, "<OFX></OFX>")).status()).toBe(404);

  // Real records in their own book: only the check of the account can refuse these. The owner reads the same addresses.
  const real = withRecord(ids, payments, inBook);
  expect(real.length).toBeGreaterThan(30);
  expect(await unexpected(stranger, real, 404)).toEqual([]);
  const reads = [...inHers.filter(({ template }) => !template.includes("{id}")), ...real].filter(({ method }) => method === "GET");
  expect(reads.length).toBeGreaterThan(15);
  expect(await unexpected(context, reads, 200)).toEqual([]);

  const values = { book_id: own.id, book: own.id, category: own.category("Marketing"), responsible: bruno.id };
  const hers = withRecord(ids, payments, values);
  expect(hers.length).toBeGreaterThan(25);
  expect(await unexpected(stranger, hers, 404)).toEqual([]);

  const entry = { action_id: randomUUID(), date: "2026-10-01", description: "x", payment_method: "pix", amount: 1, status: "settled", frequency: "once" };
  const naming = { category: own.category("Marketing") };
  const entries = `/finance/books/${own.id}/entries`;
  for (const [field, path, body] of [
    ["category", entries, { ...entry, category: ids.categories }],
    ["account", entries, { ...entry, ...naming, account }],
    ["card", entries, { ...entry, ...naming, payment_method: "credit_card", status: "pending", card: ids.cards }],
    ["responsible", `/finance/books/${own.id}/charges`, {
      action_id: randomUUID(), name: "x", payment_method: "pix", amount: 1, frequency: "monthly", due_day: 1, notice_day: 1,
      ...naming, notify: true, responsible: me.id,
    }],
  ] as const) {
    expect(await call(stranger, "POST", path, body)).toMatchObject({ status: 422, body: { error: { field } } });
  }
  const seen = JSON.stringify(await snapshot(stranger, [own]));
  for (const secret of ["da Ana", company.id, personal.id, ...Object.values(ids)]) expect(seen).not.toContain(secret);
  expect(await snapshot(context, [company, personal])).toEqual(before);
});

for (const [name, role] of [["Bruno", "broker"], ["Clara", "assistant"], ["Dora", "admin"]] as const) {
  test(`${role} without the grant opens no finance: menu, address and every route`, async ({ context, newContext }) => {
    await signUpOwner(context, "Ana");
    const book = await createBook(context, "Empresa", "business");
    const member = await newContext();
    await joinAccount(context, member, name, role);
    const page = await member.newPage();
    await page.goto("/");
    await expect(page.getByRole("link", { name: "Clientes" }).filter({ visible: true }).first()).toBeVisible();
    await expect(page.getByRole("link", { name: /^Financeiro/ })).toHaveCount(0);
    await expect(page.getByText("Cobranças a vencer")).toHaveCount(0);
    for (const path of ["", "/lancamentos", "/comissoes", "/ajustes?secao=livros&novo=1"]) {
      await page.goto(`/financeiro${path}`);
      await expect(page.getByText("Acesso não permitido")).toBeVisible();
    }
    const all = routes({ book_id: book.id, book: book.id });
    expect(all.length).toBeGreaterThan(70);
    expect(await unexpected(member, all, 403)).toEqual([]);
    expect((await upload(member, book.id, randomUUID(), "<OFX></OFX>")).status()).toBe(403);
    expect(await get(context, "/finance/books")).toHaveLength(1);
  });
}

test("a member sees only the books that the owner opened, and nothing of the other side of a transfer", async ({ context, page, newContext }) => {
  test.setTimeout(180_000);
  await signUpOwner(context, "Ana");
  const { company, personal, received, ids } = await fill(context);
  const broker = await newContext();
  const { name } = await joinAccount(context, broker, "Bruno", "broker");
  const theirs = await broker.newPage();

  await test.step("the grant opens the area, still without a book", async () => {
    await page.goto("/configuracoes/membros");
    await button(page, `Gerenciar ${name}`).click();
    await page.getByRole("checkbox", { name: "Pode ver o financeiro" }).click();
    await button(page, "Salvar").click();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await theirs.goto("/financeiro");
    await expect(theirs.getByText("Nenhum livro liberado para você")).toBeVisible();
    expect(await get(broker, "/finance/books")).toEqual([]);
    expect((await call(broker, "GET", "/finance/commissions?view=to_review")).status).toBe(403);
  });

  const share = async (book: Book, opens: boolean) => {
    await page.goto("/financeiro/ajustes?secao=livros");
    await button(page, `Gerenciar ${book.name}`).click();
    const form = dialog(page, book.name);
    const member = form.getByRole("checkbox", { name: new RegExp(`^${name}`) });
    await expect(member).toBeChecked({ checked: !opens });
    await member.click();
    await form.getByRole("button", { name: "Salvar", exact: true }).click();
    await expect(page.getByText("Livro atualizado.")).toBeVisible();
  };
  await test.step("the owner opens the company book on the screen", () => share(company, true));

  await test.step("the member works in it and does not discover the other", async () => {
    await theirs.goto(place("", company, october));
    await expect.poll(async () => (await statement(theirs, "Outubro de 2026")).Retiradas).toEqual(["-50,00", "-50,00"]);
    await theirs.goto(place("/lancamentos", company, october));
    await button(theirs, /^Transferência com outro livro/).click();
    await expect(theirs.getByText("Só quem tem acesso aos dois livros pode alterar.")).toBeVisible();
    await expect(theirs.locator("body")).not.toContainText(/Pessoal da Ana|secreta/);
    await theirs.goto(place("", personal, october));
    await expect(theirs.getByText("Livro não encontrado")).toBeVisible();

    const seen = JSON.stringify(await snapshot(broker, [company], ["/finance/books", "/finance/charge-notices"]));
    for (const secret of [personal.id, "Pessoal da Ana", "secreta"]) expect(seen).not.toContain(secret);
    const inBook = { book_id: personal.id, company_book: company.id, personal_book: personal.id, book: personal.id };
    const hidden = { entries: received.id, categories: received.category.id };
    // Criterion 34: one side of this transfer is in the open book, so the member knows of it and only cannot change it.
    expect(await unexpected(broker, withRecord({ transfers: ids.transfers }, {}, inBook), 403)).toEqual([]);
    const there = [
      ...routes(inBook).filter(({ path, body }) => `${path}${JSON.stringify(body)}`.includes(personal.id)),
      ...withRecord(hidden, {}, inBook),
    ];
    // Renaming, sharing and removing books is of the owner alone.
    const ofBooks = there.filter(({ template, method }) => template.endsWith("{book_id}") && method !== "GET");
    expect(await unexpected(broker, ofBooks, 403)).toEqual([]);
    expect(await unexpected(broker, there.filter((route) => !ofBooks.includes(route)), 404)).toEqual([]);
    await createEntry(broker, await readBook(broker, { ...company, kind: "business", version: 1 }), {
      category: "Marketing",
      date: "2026-10-03",
      amount: 700,
      description: "Do Bruno",
    });
  });

  await test.step("a book closed again closes only that one, for who goes on in the other", async () => {
    const books = async () => (await get<Schemas["BookDto"][]>(broker, "/finance/books")).map(({ id }) => id).sort();
    const entry = `/finance/books/${personal.id}/entries/${received.id}`;
    await share(personal, true);
    expect(await books()).toEqual([company.id, personal.id].sort());
    expect((await call(broker, "GET", entry)).status).toBe(200);
    await theirs.goto(place("", personal, october));
    await expect.poll(async () => (await statement(theirs, "Outubro de 2026")).Receitas).toEqual(["50,00", "50,00"]);

    await share(personal, false);
    expect(await books()).toEqual([company.id]);
    for (const path of [entry, `/finance/books/${personal.id}/entries`, `/finance/books/${personal.id}/catalog`]) {
      expect((await call(broker, "GET", path)).status, path).toBe(404);
    }
    await theirs.reload();
    await expect(theirs.getByText("Livro não encontrado")).toBeVisible();
    await expect(theirs.locator("body")).not.toContainText("Pessoal da Ana");
    await theirs.goto(place("/lancamentos", company, october));
    await expect(button(theirs, "Do Bruno")).toBeVisible();
  });

  await test.step("who loses the grant is stopped on the next request", async () => {
    await page.goto("/configuracoes/membros");
    await button(page, `Gerenciar ${name}`).click();
    await page.getByRole("checkbox", { name: "Pode ver o financeiro" }).click();
    await button(page, "Salvar").click();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    expect((await call(broker, "GET", `/finance/books/${company.id}/entries`)).status).toBe(403);
    await theirs.goto(place("/lancamentos", company));
    await expect(theirs.getByText("Acesso não permitido")).toBeVisible();
  });
  await page.goto(place("/lancamentos", company, october));
  await expect(button(page, "Do Bruno")).toBeVisible();
});
