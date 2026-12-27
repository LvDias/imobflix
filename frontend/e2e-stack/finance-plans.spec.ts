import type { Page } from "@playwright/test";
import { createBook, createEntry, dialog, october, place } from "./finance";
import { button, expect, get, region, signUpOwner, test, type Schemas } from "./test";

const businessDay = () => new Intl.DateTimeFormat("sv-SE", { timeZone: "America/Sao_Paulo" }).format(new Date());

/** The 10th of a month before this one. */
function monthsAgo(months: number) {
  const [year, month] = businessDay().split("-").map(Number);
  return new Date(Date.UTC(year, month - 1 - months, 10)).toISOString().slice(0, 10);
}

test("a budget goes from inside the limit to over it, and holds only from its month on", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const book = await createBook(context, "Empresa", "business");
  const spend = (amount: number, date = "2026-10-10") =>
    createEntry(context, book, { category: "Marketing", date, amount, description: "Anúncio", status: "pending" });
  await spend(39_999);
  await page.goto(place("/metas", book, october));
  const month = region(page, "Metas do mês");
  await month.getByRole("button", { name: "Definir meta", exact: true }).first().click();
  const form = dialog(page, "Definir meta");
  await form.getByLabel("Categoria").selectOption("Marketing");
  await form.getByLabel("Limite por mês, em reais").fill("500,00");
  await form.getByRole("button", { name: "Salvar" }).click();
  await expect(month.getByText(/Atenção|Estourou/)).toHaveCount(0);
  await expect(month.getByText("79,9%")).toBeVisible();
  await expect(month.getByText(/^Restam R\$\s100,01$/)).toBeVisible();

  await spend(1);
  await page.reload();
  await expect(month.getByText("Atenção")).toBeVisible();
  await spend(10_000);
  await page.reload();
  await expect(month.getByText("100,0%")).toBeVisible();
  await expect(month.getByText("Atenção")).toBeVisible();
  await spend(1);
  await page.reload();
  await expect(month.getByText("Estourou")).toBeVisible();
  await expect(month.getByText(/^R\$\s0,01 acima da meta$/)).toBeVisible();

  await page.goto(place("/metas", book, { ano: "2026", mes: "9" }));
  await expect(month.getByText("Nenhuma meta definida")).toBeVisible();
  await page.goto(place("/metas", book, { ano: "2026", mes: "11" }));
  await expect(month.getByText(/^R\$\s0,00 de R\$\s500,00$/)).toBeVisible();
});

async function fillLoan(page: Page, { name, installment, total, paid, rate }: Record<"name" | "installment" | "total" | "paid" | "rate", string>) {
  await button(page, "Novo empréstimo").click();
  const form = dialog(page, "Novo empréstimo");
  await form.getByLabel("Nome", { exact: true }).fill(name);
  await form.getByLabel("Valor da parcela em reais").fill(installment);
  if (rate) await form.getByLabel(/^Taxa de juros ao mês/).fill(rate);
  await form.getByRole("button", { name: "Continuar" }).click();
  await form.getByLabel("Total de parcelas").fill(total);
  await form.getByLabel("Parcelas já pagas").fill(paid);
  await form.getByLabel("Vencimento da próxima parcela").fill("2027-01-10");
  await form.getByRole("button", { name: "Salvar" }).click();
  await expect(form).toHaveCount(0);
}

async function fillDebt(page: Page, name: string, balance: string, rate: string, payment: string) {
  await button(page, /^Nova dívida/).first().click();
  const form = page.getByRole("dialog");
  await form.getByLabel("Nome da dívida").fill(name);
  await form.getByLabel("Saldo devedor em reais").fill(balance);
  await form.getByLabel("Taxa de juros ao mês (%)").fill(rate);
  await form.getByLabel("Pagamento por mês em reais").fill(payment);
  await form.getByRole("button", { name: "Salvar" }).click();
  await expect(form).toHaveCount(0);
}

test("the reserve, the debts and the net worth match the count by hand", async ({ page, context }) => {
  test.setTimeout(180_000);
  await signUpOwner(context, "Ana");
  const book = await createBook(context, "Pessoal", "personal");
  const base = { payment_method: "pix" as const };
  const entry = (category: string, months: number, amount: number, description: string, more = {}) =>
    createEntry(context, book, { ...base, category, date: monthsAgo(months), amount, description, ...more });
  await entry("Essencial", 2, 60_000, "Mercado");
  await entry("Essencial", 1, 120_000, "Mercado");
  await entry("Baixo risco", 2, 200_000, "Aplicação");
  await entry("Resgate de baixo risco", 1, 50_000, "Resgate");
  await entry("Resgate de baixo risco", 1, 30_000, "Resgate que não caiu", { status: "pending" });
  await entry("Alto risco", 2, 10_000, "Aplicação de risco");
  await entry("Resgate de alto risco", 1, 12_000, "Resgate maior que o investido");

  await test.step("reserve: 2.000 - 500 saved; two complete months of 600 and 1.200 average 900, times 6 is 5.400", async () => {
    await page.goto(place("/metas", book));
    const reserve = region(page, "Reserva");
    await expect(reserve.getByText(/^R\$\s1\.500,00 guardados$/)).toBeVisible();
    await expect(reserve.getByText(/^Meta: R\$\s5\.400,00, o equivalente a 6 meses de gastos\.$/)).toBeVisible();
    await expect(reserve.getByText(/^Faltam R\$\s3\.900,00$/)).toBeVisible();
    await reserve.getByRole("button", { name: "Editar meta da reserva" }).click();
    const form = dialog(page, "Editar meta da reserva");
    await form.getByLabel("Meses de gastos").fill("1");
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(reserve.getByText("Meta atingida")).toBeVisible();
  });

  await test.step("loans: the sum without a rate, the present value with one, and a paid installment", async () => {
    await page.goto(place("/dividas", book));
    await fillLoan(page, { name: "Carro", installment: "500,00", total: "10", paid: "4", rate: "" });
    // 1.000 / 1,01 + 1.000 / 1,01² + 1.000 / 1,01³ = 990,0990 + 980,2960 + 970,5901
    await fillLoan(page, { name: "Reforma", installment: "1.000,00", total: "5", paid: "2", rate: "1" });
    await expect(page.getByText(/^Saldo devedor R\$\s3\.000,00$/)).toBeVisible();
    await expect(page.getByText(/^Saldo devedor R\$\s2\.940,99$/)).toBeVisible();
    await button(page, "Registrar parcela paga de Carro").click();
    const form = dialog(page, "Registrar parcela paga de Carro");
    await expect(form.getByLabel("Categoria")).toHaveValue(book.category("Amortização"));
    await form.getByRole("button", { name: "Registrar parcela 5" }).click();
    await expect(page.getByText("Parcela registrada. Faltam 5.")).toBeVisible();
    await expect(page.getByText(/^Saldo devedor R\$\s2\.500,00$/)).toBeVisible();
    const [paid] = await get<Schemas["EntryDto"][]>(context, `/finance/books/${book.id}/entries?category=${book.category("Amortização")}`);
    expect(paid).toMatchObject({ amount: 50_000, date: businessDay(), status: "settled", origin: "loan" });
  });

  await test.step("card debts: highest rate first, and what an extra payment saves", async () => {
    // 1.000 at 10%: 1.100 - 600 = 500, then 550: two months and 150,00 of interest. With 500,00 more, one month and 100,00.
    await fillDebt(page, "Dívida cara", "1.000,00", "10", "600,00");
    await expect(page.getByText(/^No ritmo atual, você quita tudo em 2 meses e paga R\$\s150,00 de juros\.$/)).toBeVisible();
    await page.getByRole("button", { name: /^E se você pagar mais por mês/ }).click();
    await page.getByLabel("Pagamento extra por mês em reais (opcional)").fill("500,00");
    await button(page, "Simular").click();
    await expect(page.getByText(/^Pagando R\$\s500,00 a mais por mês, você quita em 1 mês em vez de 2 e economiza R\$\s50,00 em juros\.$/)).toBeVisible();
    await fillDebt(page, "Dívida barata", "300,00", "2", "306,00");
    const names = await page.getByRole("button", { name: /^Dívida / }).allTextContents();
    expect(names).toEqual(["Dívida cara", "Dívida barata"]);
  });

  await test.step("net worth: 40.000 + 1.500 - (1.000 + 300) - (2.500 + 2.940,99) = 34.759,01", async () => {
    await page.goto(place("/patrimonio", book));
    await button(page, "Novo bem").first().click();
    const form = dialog(page, "Novo bem");
    await form.getByLabel("Nome do bem").fill("Carro");
    await form.getByLabel("Tipo").selectOption("Veículo");
    await form.getByLabel("Valor estimado em reais").fill("40.000,00");
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(form).toHaveCount(0);
    const parts = region(page, "Composição");
    await expect(parts).toContainText(/Bens.*40\.000,00.*Investimentos acumulados.*1\.500,00.*Dívidas de cartão.*1\.300,00.*Empréstimos.*5\.440,99.*Patrimônio líquidoR\$\s34\.759,01/);
  });
});
