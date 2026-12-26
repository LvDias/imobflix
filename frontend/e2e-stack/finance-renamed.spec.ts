import { randomUUID } from "node:crypto";
import type { Page } from "@playwright/test";
import { createBook, dialog, place, type Book } from "./finance";
import { button, expect, get, send, signUpOwner, test, type Schemas } from "./test";

async function rename(page: Page, name: string, field: string, next: string, details?: RegExp) {
  await button(page, name).click();
  const form = dialog(page, name);
  if (details) await form.getByRole("button", { name: details }).click();
  await form.getByLabel(field, { exact: true }).fill(next);
  await form.getByRole("button", { name: "Salvar" }).click();
  await expect(form).toHaveCount(0);
}

/** The payment of the record with the new name leads to its entry, which keeps the old one, and from there to the month. */
async function expectEntry(page: Page, book: Book, name: string, entry: { id: string; description: string }, others: string[]) {
  await button(page, name).click();
  await dialog(page, name).getByRole("link", { name: /^Ver lançamento/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Lançamentos" })).toBeVisible();
  await expect(button(page, entry.description)).toBeVisible();
  for (const other of others) await expect(button(page, other)).toHaveCount(0);
  const { searchParams } = new URL(page.url());
  expect([searchParams.get("livro"), searchParams.get("lancamento")]).toEqual([book.id, entry.id]);
  await button(page, "Ver todos os lançamentos").click();
  for (const each of [entry.description, ...others]) await expect(button(page, each)).toBeVisible();
}

test("a paid charge and a paid loan lead to their entries after they are renamed", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const book = await createBook(context, "Empresa", "business");
  const [me] = await get<Schemas["MemberDto"][]>(context, "/members");
  const at = `/finance/books/${book.id}`;
  const category = book.category("Marketing");
  const charge = await send<Schemas["ChargeDto"]>(context, "POST", `${at}/charges`, {
    action_id: randomUUID(), name: "Aluguel", payment_method: "pix", amount: 15_000, frequency: "monthly", due_day: 10,
    notice_day: 5, category, responsible: me.id, notify: true, paid_until: "2026-10-10",
  });
  await send(context, "POST", `${at}/charges/${charge.id}/payments`, { due_date: "2026-11-10", date: "2026-11-09", amount: 15_000 });
  const loan = await send<Schemas["LoanDto"]>(context, "POST", `${at}/loans`, {
    action_id: randomUUID(), name: "Carro", installment: 120_000, total_installments: 48, paid_installments: 11,
    next_due_on: "2026-11-10", monthly_rate: null,
  });
  await send(context, "POST", `${at}/loans/${loan.id}/payments`, { number: 12, amount: 120_000, date: "2026-11-10", category });
  const entries = await get<Schemas["EntryDto"][]>(context, `${at}/entries?year=2026`);
  const [installment, rent] = entries;
  expect(entries.map(({ description }) => description)).toEqual(["Carro (12/48)", "Aluguel"]);

  await test.step("the charge", async () => {
    await page.goto(place("/avisos", book));
    await rename(page, "Aluguel", "Cobrança", "Sala comercial", /^Dados da cobrança/);
    await expectEntry(page, book, "Sala comercial", rent, [installment.description]);
  });

  await test.step("the loan", async () => {
    await page.goto(place("/dividas", book));
    await rename(page, "Carro", "Nome", "Financiamento do carro");
    await expectEntry(page, book, "Financiamento do carro", installment, [rent.description]);
  });
});
