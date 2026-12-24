import { randomUUID } from "node:crypto";
import type { BrowserContext } from "@playwright/test";
import { addEntry, createBook, place, type Book } from "./finance";
import { forgetInvoicesOf } from "./stack";
import { button, expect, get, heading, send, signUpOwner, test, type Schemas } from "./test";

type Entry = Schemas["EntryDto"];

const newCard = async (context: BrowserContext, book: Book, closing_day: number) =>
  send<Schemas["CardDto"]>(context, "POST", `/finance/books/${book.id}/cards`, {
    action_id: randomUUID(),
    name: `Cartão dia ${closing_day}`,
    limit: 1_000_000,
    closing_day,
    due_day: 10,
  });

const buy = (context: BrowserContext, book: Book, card: string, date: string, installments: number) =>
  send<Entry[]>(context, "POST", `/finance/books/${book.id}/entries`, {
    action_id: randomUUID(),
    category: book.category("Marketing"),
    date,
    amount: installments * 25_000 + 1,
    description: "Compra",
    payment_method: "credit_card",
    status: "pending",
    frequency: "once",
    card,
    installments,
  });

/** What an invoice has, from the invoice itself and not from the entry. */
async function invoiceOf(context: BrowserContext, book: Book, card: string, closing: string) {
  const { entries, summary, next } = await get<Schemas["InvoiceDto"]>(
    context,
    `/finance/books/${book.id}/cards/${card}/invoices/${closing}`,
  );
  return { parts: entries.map(({ installment }) => installment?.number), total: summary.total, next: next.closing_on };
}

const entriesOf = (context: BrowserContext, book: Book) =>
  get<Entry[]>(context, `/finance/books/${book.id}/entries?year=2027&per_page=100`);
const datesOf = async (context: BrowserContext, book: Book) =>
  (await entriesOf(context, book)).map(({ date }) => date).sort();

/**
 * Worked out by hand. February of 2027 has 28 days, so a card that closes on 29 or 30 closes on the 28th in it.
 * By the date alone, the part of February falls in the invoice of the first part and the one after has none.
 */
const purchases = [
  {
    closing: 28,
    dates: ["2027-01-30", "2027-02-28", "2027-03-30", "2027-04-30"],
    invoices: ["2027-02-28", "2027-03-28", "2027-04-28", "2027-05-28"],
  },
  {
    closing: 29,
    dates: ["2027-01-30", "2027-02-28", "2027-03-30", "2027-04-30"],
    invoices: ["2027-02-28", "2027-03-29", "2027-04-29", "2027-05-29"],
  },
  {
    closing: 30,
    dates: ["2027-01-31", "2027-02-28", "2027-03-31", "2027-04-30"],
    invoices: ["2027-02-28", "2027-03-30", "2027-04-30", "2027-05-30"],
  },
  // Bought on the closing day: the first part is still of the invoice that closes on it.
  {
    closing: 28,
    dates: ["2027-01-28", "2027-02-28", "2027-03-28", "2027-04-28"],
    invoices: ["2027-01-28", "2027-02-28", "2027-03-28", "2027-04-28"],
  },
];

for (const { closing, dates, invoices } of purchases) {
  test(`a purchase on ${dates[0]} on a card that closes on ${closing} has one part in each invoice`, async ({ context }) => {
    await signUpOwner(context, "Ana");
    const book = await createBook(context, "Empresa da Ana", "business");
    const { id: card } = await newCard(context, book, closing);
    const parts = await buy(context, book, card, dates[0], 4);
    expect(parts.map(({ date }) => date)).toEqual(dates);

    const expected = [25_001, 25_000, 25_000, 25_000];
    for (const [index, closing_on] of invoices.entries()) {
      const { parts, total, next } = await invoiceOf(context, book, card, closing_on);
      expect([parts, total], closing_on).toEqual([[index + 1], expected[index]]);
      // The invoices are neighbours: none is skipped.
      if (index < 3) expect(next).toBe(invoices[index + 1]);
      else expect((await invoiceOf(context, book, card, next)).parts).toEqual([]);
    }
    expect(await datesOf(context, book)).toEqual(dates);
  });
}

test("the screen puts one part in each invoice of a whole year", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const book = await createBook(context, "Empresa da Ana", "business");
  const { id: card } = await newCard(context, book, 30);
  await page.goto(place("/lancamentos", book, { ano: "2027", mes: "1" }));
  await addEntry(page, {
    amount: "1.200,00",
    description: "Notebook",
    category: "Marketing",
    date: "2027-01-31",
    source: "Cartão dia 30",
    installments: "12",
  });

  // By hand: the 30th of each month, except the end of February.
  const closings = ["2027-02-28", "2027-03-30", "2027-04-30", "2027-05-30", "2027-06-30", "2027-07-30"];
  closings.push("2027-08-30", "2027-09-30", "2027-10-30", "2027-11-30", "2027-12-30", "2028-01-30");
  for (const [index, closing] of closings.entries()) {
    const { parts, total } = await invoiceOf(context, book, card, closing);
    expect([parts, total], closing).toEqual([[index + 1], 10_000]);
  }

  await page.goto(place("/cartoes", book, { cartao: card, fatura: "2027-02-28" }));
  for (const [month, part] of [
    ["março", "1 de 12"],
    ["abril", "2 de 12"],
    ["maio", "3 de 12"],
  ]) {
    await expect(heading(page, `Cartão dia 30 · Fatura de ${month} de 2027`, 2)).toBeVisible();
    await expect(page.getByRole("cell", { name: part, exact: true })).toBeVisible();
    await expect(page.getByRole("cell", { name: / de 12$/ })).toHaveCount(1);
    await button(page, "Próxima fatura").click();
  }
});

test("a purchase saved before the change stays as it was until each part is moved by hand", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const book = await createBook(context, "Empresa da Ana", "business");
  const { id: card } = await newCard(context, book, 30);
  const { dates, invoices } = purchases[2];
  const parts = await buy(context, book, card, dates[0], 4);
  forgetInvoicesOf(parts.map(({ id }) => id));
  const placed = async () => {
    const all = await Promise.all(invoices.map((closing) => invoiceOf(context, book, card, closing)));
    return all.map(({ parts }) => parts.toSorted());
  };

  await test.step("two parts share an invoice twice, and another purchase does not touch them", async () => {
    expect(await placed()).toEqual([[1, 2], [], [3, 4], []]);
    await buy(context, book, card, "2027-06-01", 2);
    expect(await placed()).toEqual([[1, 2], [], [3, 4], []]);
  });

  await test.step("each later part goes to the next invoice", async () => {
    for (const [closing, part, next] of [
      ["2027-02-28", "2 de 4", "abril"],
      ["2027-04-30", "4 de 4", "junho"],
    ]) {
      await page.goto(place("/cartoes", book, { cartao: card, fatura: closing }));
      const row = page.getByRole("row").filter({ has: page.getByRole("cell", { name: part, exact: true }) });
      await row.getByRole("button", { name: /^Compra/ }).click();
      await page.getByRole("dialog").getByRole("button", { name: "Mover para a próxima fatura" }).click();
      await expect(page.getByText(`Movido para a fatura de ${next} de 2027.`)).toBeVisible();
      await expect(row).toHaveCount(0);
    }
    expect(await placed()).toEqual([[1], [2], [3], [4]]);
  });

  await test.step("the dates and the entries themselves did not change", async () => {
    const saved = (await entriesOf(context, book)).filter(({ id }) => parts.some((part) => part.id === id));
    const shape = (entries: Entry[]) => entries.map(({ id, date, amount, version }) => [id, date, amount, version]).sort();
    expect(shape(saved)).toEqual(shape(parts));
  });
});
