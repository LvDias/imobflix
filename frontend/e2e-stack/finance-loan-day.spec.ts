import { randomUUID } from "node:crypto";
import type { BrowserContext, Locator, Page } from "@playwright/test";
import { createBook, dialog, place, type Book } from "./finance";
import { button, call, expect, get, send, signUpOwner, test, type Schemas } from "./test";

test.describe.configure({ timeout: 180_000 });

type Loan = Schemas["LoanDto"];

const february = "2027-02-28";
const loansOf = (book: Book) => `/finance/books/${book.id}/loans`;
const dueDay = (form: Locator) => form.getByLabel("Dia do vencimento");
const shown = (day: string) => `Próxima: ${day.split("-").reverse().join("/")}`;

/** Without due_day it is the form of before, which stored the day of the date. */
const fields = (name: string, next_due_on: string, due_day?: number) => ({
  name,
  installment: 50_000,
  total_installments: 16,
  paid_installments: 2,
  next_due_on,
  monthly_rate: null,
  due_day,
});
const register = (context: BrowserContext, book: Book, ...loan: Parameters<typeof fields>) =>
  send<Loan>(context, "POST", loansOf(book), { action_id: randomUUID(), ...fields(...loan) });

async function read(context: BrowserContext, book: Book, id: string) {
  const found = (await get<Loan[]>(context, loansOf(book))).find((loan) => loan.id === id);
  if (!found) throw new Error(`no loan ${id}`);
  return found;
}
const dueOf = async (context: BrowserContext, book: Book, id: string) => {
  const { next_due_on, due_day } = await read(context, book, id);
  return [next_due_on, due_day];
};

/** Pays the next installment and says when the one after it is due. */
async function pay(context: BrowserContext, book: Book, id: string) {
  const { paid_installments, installment: amount } = await read(context, book, id);
  const paid = await send<Loan>(context, "POST", `${loansOf(book)}/${id}/payments`, {
    number: paid_installments + 1,
    amount,
    date: "2026-12-01",
    category: book.category("Amortização"),
  });
  return paid.next_due_on;
}

async function undo(context: BrowserContext, book: Book, id: string) {
  const [last] = await get<Schemas["LoanPaymentDto"][]>(context, `${loansOf(book)}/${id}/payments`);
  await send(context, "DELETE", `${loansOf(book)}/${id}/payments/${last.id}`);
  return (await read(context, book, id)).next_due_on;
}

async function edit(page: Page, book: Book, name: string, change: (form: Locator) => Promise<void>) {
  await page.goto(place("/dividas", book));
  await button(page, name).click();
  const form = dialog(page, name);
  await change(form);
  await form.getByRole("button", { name: "Salvar" }).click();
  await expect(form).toHaveCount(0);
}

test("a loan due on the 31st, typed when February is next, comes back to the 31st after each shorter month", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const book = await createBook(context, "Pessoal", "personal");
  await page.goto(place("/dividas", book));

  await test.step("the form asks the day, guesses none and saves nothing without it", async () => {
    await button(page, "Novo empréstimo").click();
    const form = dialog(page, "Novo empréstimo");
    await form.getByLabel("Nome", { exact: true }).fill("Carro");
    await form.getByLabel("Valor da parcela em reais").fill("500,00");
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByLabel("Total de parcelas").fill("16");
    await form.getByLabel("Parcelas já pagas").fill("2");
    await form.getByLabel("Vencimento da próxima parcela").fill("2027-01-31");
    await expect(dueDay(form)).toHaveCount(0);
    await form.getByLabel("Vencimento da próxima parcela").fill(february);
    await expect(dueDay(form)).toHaveValue("");
    await expect(dueDay(form).getByRole("option")).toHaveText(["Escolha", "Dia 28", "Dia 29", "Dia 30", "Dia 31"]);
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(form.getByText("Escolha o dia do vencimento.")).toBeVisible();
    expect(await get<Loan[]>(context, loansOf(book))).toEqual([]);
    await dueDay(form).selectOption("Dia 31");
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(form).toHaveCount(0);
    await expect(page.getByText(shown(february))).toBeVisible();
  });
  const [{ id }] = await get<Loan[]>(context, loansOf(book));
  expect(await dueOf(context, book, id)).toEqual([february, 31]);

  await test.step("paid on the screen, the next one is on 31/03", async () => {
    await button(page, "Registrar parcela paga de Carro").click();
    await dialog(page, "Registrar parcela paga de Carro").getByRole("button", { name: "Registrar parcela 3" }).click();
    await expect(page.getByText("Parcela registrada. Faltam 13.")).toBeVisible();
    await expect(page.getByText(shown("2027-03-31"))).toBeVisible();
  });

  // By hand: the last day of each month, up to a February of 29 days.
  const months = [
    "2027-04-30", "2027-05-31", "2027-06-30", "2027-07-31", "2027-08-31", "2027-09-30",
    "2027-10-31", "2027-11-30", "2027-12-31", "2028-01-31", "2028-02-29", "2028-03-31",
  ];
  const paid: string[] = [];
  while (paid.length < months.length) paid.push(await pay(context, book, id));
  expect(paid).toEqual(months);

  await test.step("undone one by one, the dates come back the same way", async () => {
    const undone: string[] = [];
    while (undone.length < months.length) undone.push(await undo(context, book, id));
    expect(undone).toEqual(["2027-03-31", ...months.slice(0, -1)].toReversed());
    await page.reload();
    await button(page, "Carro").click();
    await dialog(page, "Carro").getByRole("button", { name: "Desfazer última parcela" }).click();
    await button(page, "Desfazer parcela").click();
    await expect(page.getByText(shown(february))).toBeVisible();
    expect(await dueOf(context, book, id)).toEqual([february, 31]);
  });
});

test("each day that 28/02 may stand for gives its own dates, and one that does not fit is refused", async ({ context }) => {
  await signUpOwner(context, "Ana");
  const book = await createBook(context, "Pessoal", "personal");
  for (const [day, ...dates] of [
    [28, "2027-03-28", "2027-04-28", "2027-05-28"],
    [29, "2027-03-29", "2027-04-29", "2027-05-29"],
    [30, "2027-03-30", "2027-04-30", "2027-05-30"],
    [31, "2027-03-31", "2027-04-30", "2027-05-31"],
  ] as const) {
    const { id } = await register(context, book, `Dia ${day}`, february, day);
    const paid: string[] = [];
    while (paid.length < dates.length) paid.push(await pay(context, book, id));
    expect(paid, `day ${day}`).toEqual(dates);
  }

  const saved = await get<Loan[]>(context, loansOf(book));
  for (const [date, day] of [[february, 27], ["2027-02-27", 31], ["2027-03-30", 31], ["2027-04-30", 29], [february, 0], [february, 32]] as const) {
    const refused = await call<Schemas["ErrorBody"]>(context, "POST", loansOf(book), { action_id: randomUUID(), ...fields("Não cabe", date, day) });
    expect([refused.status, refused.body?.error?.field], `${date} on day ${day}`).toEqual([422, "due_day"]);
  }
  expect(await get<Loan[]>(context, loansOf(book))).toEqual(saved);
});

test("a loan of before stays on the day it had until the person chooses another", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const book = await createBook(context, "Pessoal", "personal");
  const { id } = await register(context, book, "Antigo", february);
  const due = () => dueOf(context, book, id);

  await test.step("nobody guesses the 31st for it, and changing something else keeps its day", async () => {
    expect(await due()).toEqual([february, 28]);
    expect(await pay(context, book, id)).toBe("2027-03-28");
    expect(await undo(context, book, id)).toBe(february);
    await edit(page, book, "Antigo", async (form) => {
      await expect(dueDay(form)).toHaveValue("28");
      await form.getByLabel("Nome", { exact: true }).fill("Reforma");
    });
    expect(await due()).toEqual([february, 28]);
  });

  await test.step("the day chosen on the form counts from the next month on", async () => {
    await edit(page, book, "Reforma", async (form) => {
      await dueDay(form).selectOption("Dia 31");
    });
    expect(await due()).toEqual([february, 31]);
    expect(await pay(context, book, id)).toBe("2027-03-31");
    expect(await pay(context, book, id)).toBe("2027-04-30");
  });

  await test.step("a tab still open from before, which sends no day, does not lose it", async () => {
    const { version } = await read(context, book, id);
    await send(context, "PUT", `${loansOf(book)}/${id}`, { ...fields("Reforma", "2027-04-30"), paid_installments: 4, version });
    expect(await due()).toEqual(["2027-04-30", 31]);
  });

  await test.step("changed to the 30th, it stays there, also when the form does not ask", async () => {
    await edit(page, book, "Reforma", async (form) => {
      await expect(dueDay(form)).toHaveValue("31");
      await dueDay(form).selectOption("Dia 30");
    });
    expect(await pay(context, book, id)).toBe("2027-05-30");
    await edit(page, book, "Reforma", async (form) => {
      await expect(dueDay(form)).toHaveCount(0);
      await form.getByLabel("Nome", { exact: true }).fill("Telhado");
    });
    expect(await due()).toEqual(["2027-05-30", 30]);
  });

  await test.step("one that already left February takes the day of the date typed again", async () => {
    const late = await register(context, book, "Já em março", "2027-03-28");
    await edit(page, book, "Já em março", async (form) => {
      await form.getByLabel("Vencimento da próxima parcela").fill("2027-03-31");
      await expect(dueDay(form)).toHaveCount(0);
    });
    expect(await dueOf(context, book, late.id)).toEqual(["2027-03-31", 31]);
    expect(await pay(context, book, late.id)).toBe("2027-04-30");
    expect(await pay(context, book, late.id)).toBe("2027-05-31");
  });
});
