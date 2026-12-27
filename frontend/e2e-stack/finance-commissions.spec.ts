import type { Page } from "@playwright/test";
import { closedDeal, commissions, createBook, createEntry, dialog, place, readBook, readyDeal, statement } from "./finance";
import { button, expect, get, heading, region, send, signUpOwner, test, type Schemas } from "./test";

type Entry = Schemas["EntryDto"];
const deal = "Casa Inventada · Bia Inventada";
const november = { ano: "2026", mes: "11" };

async function closeOnScreen(page: Page, id: string, fee: string) {
  await page.goto(`/negocios/${id}`);
  await button(page, "Fechar negócio").click();
  const sheet = page.getByRole("dialog");
  await sheet.getByLabel("Honorários em reais").fill(fee);
  await sheet.getByRole("button", { name: "Fechar negócio" }).click();
  await expect(page.getByText(/^Negócio fechado em /)).toBeVisible();
}

async function reopenOnScreen(page: Page, id: string) {
  await page.goto(`/negocios/${id}`);
  await button(page, "Reabrir").click();
  const sheet = page.getByRole("dialog");
  await sheet.getByLabel("Motivo").fill("Banco pediu outro contrato");
  await sheet.getByRole("button", { name: "Reabrir negócio" }).click();
  await expect(page.getByText("Negócio reaberto.")).toBeVisible();
}

/** Opens a list again until the event of the deal gets there. */
async function openList(page: Page, slug: string, text: string | RegExp) {
  await expect(async () => {
    await page.goto(`/financeiro/comissoes?ver=${slug}`);
    await expect(page.getByRole("main").getByText(text).first()).toBeVisible({ timeout: 3_000 });
  }).toPass({ timeout: 45_000 });
}

test("a commission is born with the deal, is confirmed in 3, received, and survives the reopening", async ({ page, context }) => {
  test.setTimeout(240_000);
  await signUpOwner(context, "Ana");
  const { id } = await readyDeal(context);
  const company = await createBook(context, "Empresa", "business");
  const income = async (title: string) => (await statement(page, title)).Receitas;
  const entries = () => get<Entry[]>(context, `/finance/books/${company.id}/entries?year=2026&text=Casa&per_page=100`);

  await test.step("the closed deal waits for the review, out of every total", async () => {
    await closeOnScreen(page, id, "10.000,00");
    await openList(page, "a-revisar", deal);
    await expect(page.getByText(/^2,5% de R\$\s400\.000,00$/)).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Comissões" }).getByRole("link", { name: "A revisar (1)" })).toBeVisible();
    expect(await entries()).toEqual([]);
  });

  await test.step("it is confirmed in three installments", async () => {
    await button(page, `Revisar ${deal}`).click();
    const form = dialog(page, "Revisar comissão");
    await expect(form.getByLabel("Categoria")).toHaveValue(company.category("Vendas diretas"));
    await expect(form.getByLabel("Valor da comissão em reais")).toHaveValue("10.000,00");
    await form.getByLabel("Receber em").fill("3");
    await form.getByLabel("Data da 1ª parcela").fill("2026-11-30");
    for (const [index, date, amount] of [[1, "2026-11-30", "3.333,34"], [2, "2026-12-30", "3.333,33"], [3, "2027-01-30", "3.333,33"]]) {
      const part = form.getByRole("group", { name: `Parcela ${index}` });
      await expect(part.getByLabel("Data")).toHaveValue(String(date));
      await expect(part.getByLabel("Valor em reais")).toHaveValue(String(amount));
    }
    await button(page, "Confirmar comissão").click();
    await expect(page.getByText("Comissão confirmada.")).toBeVisible();
    await expect(page.getByText("Nenhuma comissão para revisar")).toBeVisible();
    await page.goto(place("", company, november));
    await expect.poll(() => income("Novembro de 2026")).toEqual(["3.333,34", "0,00"]);
    await expect.poll(() => income("Ano de 2026")).toEqual(["6.666,67", "0,00"]);
  });

  await test.step("the first installment is received", async () => {
    await openList(page, "confirmadas", "0 de 3 recebidas");
    await page.getByRole("link", { name: `Ver lançamentos de ${deal}` }).click();
    const first = page.getByRole("row").filter({ hasText: "30/11/2026" });
    await first.getByRole("button", { name: /^Marcar como efetivado/ }).click();
    await dialog(page, "Marcar como efetivado").getByRole("button", { name: "Marcar como efetivado" }).click();
    await expect(page.getByText("Lançamento efetivado.")).toBeVisible();
    await expect(first).toContainText("Efetivado");
    await openList(page, "confirmadas", "1 de 3 recebidas");
  });

  await test.step("reopening the deal changes no entry and leaves a pending matter", async () => {
    const before = await entries();
    await reopenOnScreen(page, id);
    await openList(page, "pendencias", "Negócio reaberto depois do recebimento");
    await expect(page.getByText(/^Já recebido: R\$\s3\.333,34$/)).toBeVisible();
    await expect(page.getByText(/^Ainda aguardando: R\$\s6\.666,66$/)).toBeVisible();
    expect(await entries()).toEqual(before);
  });

  await test.step("closing again brings another commission, and reopening it before any payment cancels its entry", async () => {
    await closeOnScreen(page, id, "6.000,00");
    await openList(page, "a-revisar", /^Este negócio foi reaberto, e a comissão de antes/);
    await button(page, `Revisar ${deal}`).click();
    const form = dialog(page, "Revisar comissão");
    await form.getByLabel("Data", { exact: true }).fill("2026-11-30");
    await expect(form.getByLabel("Categoria")).toHaveValue(company.category("Vendas diretas"));
    await button(page, "Confirmar comissão").click();
    await expect(page.getByText("Comissão confirmada.")).toBeVisible();
    await page.goto(place("", company, november));
    await expect.poll(() => income("Novembro de 2026")).toEqual(["9.333,34", "3.333,34"]);

    await reopenOnScreen(page, id);
    await openList(page, "encerradas", /Os lançamentos passaram para Cancelado\.$/);
    await page.goto(place("", company, november));
    await expect.poll(() => income("Novembro de 2026")).toEqual(["3.333,34", "3.333,34"]);
  });

  await test.step("the pending matter is marked as resolved and the entries stay", async () => {
    await openList(page, "pendencias", deal);
    await button(page, `Marcar como resolvida: ${deal}`).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Marcar como resolvida" }).click();
    await expect(page.getByText("Pendência resolvida.", { exact: true })).toBeVisible();
    await openList(page, "confirmadas", /^Negócio reaberto\. Pendência resolvida em /);
    expect((await entries()).map(({ status, amount }) => `${status} ${amount}`).sort()).toEqual([
      "cancelled 600000",
      "pending 333333",
      "settled 333334",
    ]);
  });
});

test("a value corrected after the payment closes again on the same day, with one more commission and its warning", async ({ page, context }) => {
  test.setTimeout(180_000);
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const id = await closedDeal(context, 1_000_000);
  const [{ id: first }] = await commissions(context, "to_review");
  await send(context, "POST", `/finance/commissions/${first}/confirmation`, {
    book: company.id,
    category: company.category("Vendas diretas"),
    amount: 1_000_000,
    date: "2026-11-30",
    installments: 1,
  });
  await page.goto(place("/lancamentos", company, { comissao: first }));
  await button(page, /^Marcar como efetivado/).click();
  await dialog(page, "Marcar como efetivado").getByRole("button", { name: "Marcar como efetivado" }).click();
  await expect(page.getByText("Lançamento efetivado.")).toBeVisible();

  // The same visit: no other address is opened between the two sheets.
  await reopenOnScreen(page, id);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await button(page, "Fechar negócio").click();
  const sheet = page.getByRole("dialog");
  await expect(sheet.getByLabel("Data de fechamento")).toHaveValue("2026-11-20");
  await expect(sheet.getByText("Esta data veio do fechamento anterior. Troque se mudou.")).toBeVisible();
  await sheet.getByLabel("Honorários em reais").fill("12.000,00");
  await sheet.getByRole("button", { name: "Fechar negócio" }).click();
  await expect(page.getByText(/^Negócio fechado em 20\/11\/2026/)).toBeVisible();

  const again = /^Este negócio foi reaberto, e a comissão de antes/;
  await openList(page, "a-revisar", again);
  const waiting = await commissions(context, "to_review");
  expect(waiting).toMatchObject([{ fee: 1_200_000, closed_on: "2026-11-20", has_other_issue: true, deal: { id } }]);
  expect(await commissions(context, "issues")).toMatchObject([{ id: first, issue_reason: "received", deal: { id } }]);
  expect(await commissions(context, "confirmed")).toEqual([]);
  const entries = await get<Entry[]>(context, `/finance/books/${company.id}/entries?year=2026&text=Casa&per_page=100`);
  expect(entries.map(({ status, amount }) => `${status} ${amount}`)).toEqual(["settled 1000000"]);

  // The money is still in the book, so the warning is too.
  await send(context, "POST", `/finance/commissions/${first}/resolution`, {});
  expect(await commissions(context, "issues")).toEqual([]);
  await openList(page, "a-revisar", again);
  await button(page, `Revisar ${deal}`).click();
  await expect(dialog(page, "Revisar comissão").getByText(again)).toBeVisible();
});

test("an installment linked to another book keeps everything as it is when the deal is reopened", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const personal = await createBook(context, "Pessoal", "personal");
  const id = await closedDeal(context, 1_000_000);
  const [{ id: commission }] = await commissions(context, "to_review");
  await send(context, "POST", `/finance/commissions/${commission}/confirmation`, {
    book: company.id,
    category: company.category("Vendas diretas"),
    amount: 1_000_000,
    date: "2026-11-30",
    installments: 1,
  });
  const read = () => get<Entry[]>(context, `/finance/books/${company.id}/entries?commission=${commission}`);
  const [entry] = await read();
  const other = await createEntry(context, personal, {
    category: "Empresa",
    date: "2026-11-30",
    amount: 1_000_000,
    description: "Enviado",
    status: "pending",
  });
  const side = (book: string, { id, version }: Entry) => ({ book, id, version });
  await send(context, "POST", "/finance/pairs", { entry: side(company.id, entry), counterpart: side(personal.id, other) });

  await reopenOnScreen(page, id);
  await openList(page, "pendencias", "Negócio reaberto com parcela ligada a uma transferência");
  await expect(page.getByRole("main")).not.toContainText("Pessoal");
  await expect(page.getByText(/^Ainda aguardando: R\$\s10\.000,00$/)).toBeVisible();
  expect((await read()).map(({ status }) => status)).toEqual(["pending"]);
});

test("a commission is discarded and restored, and parts that do not add up ask before saving", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  await closedDeal(context, 1_000_000);
  await page.goto("/financeiro/comissoes");
  await expect(page.getByText(/^As comissões entram num livro do tipo Empresa \(PJ\)/)).toBeVisible();
  await expect(button(page, `Revisar ${deal}`)).toHaveCount(0);
  await page.getByRole("link", { name: "Criar livro" }).click();
  await expect(dialog(page, "Criar livro").getByRole("radio", { name: "Empresa (PJ)" })).toBeChecked();
  await dialog(page, "Criar livro").getByRole("button", { name: "Criar livro" }).click();
  await expect(button(page, `Revisar ${deal}`)).toBeVisible();
  const [created] = await get<Schemas["BookDto"][]>(context, "/finance/books");
  const company = await readBook(context, created);
  await button(page, `Descartar ${deal}`).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Descartar comissão" }).click();
  await expect(page.getByText("Comissão descartada.")).toBeVisible();
  await page.goto("/financeiro/comissoes?ver=encerradas");
  await button(page, `Restaurar ${deal}`).click();
  await expect(page.getByText("Comissão de volta em A revisar.")).toBeVisible();

  await page.goto("/financeiro/comissoes");
  await button(page, `Revisar ${deal}`).click();
  const form = dialog(page, "Revisar comissão");
  await expect(form.getByLabel("Categoria")).toHaveValue(company.category("Vendas diretas"));
  await form.getByLabel("Receber em").fill("2");
  await form.getByRole("group", { name: "Parcela 2" }).getByLabel("Valor em reais").fill("4.000,00");
  await button(page, "Confirmar comissão").click();
  const question = page.getByRole("alertdialog", { name: "Confirmar com diferença?" });
  await expect(question).toContainText(/somam R\$\s9\.000,00 e a comissão é de R\$\s10\.000,00/);
  expect(await commissions(context, "confirmed")).toEqual([]);
  await question.getByRole("button", { name: "Confirmar assim" }).click();
  await expect(page.getByText("Comissão confirmada.")).toBeVisible();
  const [{ id }] = await commissions(context, "confirmed");
  const saved = await get<Entry[]>(context, `/finance/books/${company.id}/entries?commission=${id}`);
  expect(saved.map(({ amount }) => amount).sort()).toEqual([400_000, 500_000]);
  await page.goto("/financeiro/comissoes?ver=confirmadas");
  await expect(heading(page, "Confirmadas", 2)).toBeVisible();
  await expect(region(page, "Confirmadas").getByText("0 de 2 recebidas")).toBeVisible();
});

test("a commission is divided with a partner, passed on and undone, and reopening the deal cancels both sides", async ({ page, context }) => {
  test.setTimeout(180_000);
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const id = await closedDeal(context, 1_000_000);
  const [{ id: commission }] = await commissions(context, "to_review");
  await send(context, "POST", `/finance/commissions/${commission}/confirmation`, {
    book: company.id,
    category: company.category("Vendas diretas"),
    amount: 1_000_000,
    date: "2026-11-30",
    installments: 1,
  });
  const read = async () => {
    const entries = await get<Entry[]>(context, `/finance/books/${company.id}/entries?commission=${commission}`);
    return entries.map(({ origin, status, amount, date }) => `${origin} ${status} ${amount} ${date}`).sort();
  };
  const income = (status: string) => `commission ${status} 1000000 2026-11-30`;
  const expectNovember = async (lines: Record<string, [string, string]>) => {
    await page.goto(place("", company, november));
    await expect.poll(() => statement(page, "Novembro de 2026")).toMatchObject(lines);
  };

  await test.step("the share is one expense that waits", async () => {
    await openList(page, "confirmadas", deal);
    await button(page, `Dividir com parceiro: ${deal}`).click();
    const form = dialog(page, "Dividir com parceiro");
    await form.getByLabel("Nome do parceiro").fill("Corretora Inventada");
    await form.getByLabel("Número do CRECI").fill("12345-F");
    await form.getByLabel("Estado do CRECI").selectOption("GO");
    await form.getByRole("button", { name: "Continuar" }).click();
    await expect(form.getByLabel("Categoria do gasto")).toHaveValue(company.category("Pessoas"));
    await form.getByLabel("Parte do parceiro em %").fill("40");
    await form.getByLabel("Repassar em").fill("2026-11-28");
    await form.getByRole("button", { name: "Salvar parceiro" }).click();
    await expect(page.getByText("A repassar, previsto para 28/11/2026")).toBeVisible();
    await expect(page.getByText(/^Sua parte: R\$\s6\.000,00$/)).toBeVisible();
    expect(await read()).toEqual([income("pending"), "commission_share pending 400000 2026-11-28"]);
    await expectNovember({ Receitas: ["10.000,00", "0,00"], Gastos: ["-4.000,00", "0,00"], Resultado: ["6.000,00", "0,00"] });
  });

  await test.step("it is passed on with the real day, and undoing gives the planned day back", async () => {
    await openList(page, "confirmadas", deal);
    await button(page, `Marcar como repassado: ${deal}`).click();
    const form = dialog(page, "Marcar como repassado");
    await form.getByLabel("Data do repasse").fill("2026-11-25");
    await form.getByRole("button", { name: "Marcar como repassado" }).click();
    await expect(page.getByText("Repassado em 25/11/2026")).toBeVisible();
    expect(await read()).toEqual([income("pending"), "commission_share settled 400000 2026-11-25"]);
    await expectNovember({ Gastos: ["-4.000,00", "-4.000,00"], Resultado: ["6.000,00", "-4.000,00"] });

    await openList(page, "confirmadas", deal);
    await button(page, `Desfazer repasse de ${deal}`).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Desfazer repasse" }).click();
    await expect(page.getByText("A repassar, previsto para 28/11/2026")).toBeVisible();
    expect(await read()).toEqual([income("pending"), "commission_share pending 400000 2026-11-28"]);
  });

  await test.step("reopening the deal cancels the income and the share, and the entry leads to the partner", async () => {
    await reopenOnScreen(page, id);
    await openList(page, "encerradas", /Os lançamentos passaram para Cancelado\.$/);
    expect(await read()).toEqual([income("cancelled"), "commission_share cancelled 400000 2026-11-28"]);
    await page.goto(place("/lancamentos", company, { comissao: commission }));
    await button(page, /^Repasse da comissão: Casa Inventada/).click();
    await page.getByRole("link", { name: "abra a comissão" }).click();
    await button(page, `Tirar parceiro de ${deal}`).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Tirar parceiro" }).click();
    await expect(page.getByText("Parceiro retirado.")).toBeVisible();
    await expect(page.getByText(/Corretora Inventada/)).toHaveCount(0);
    expect(await read()).toEqual([income("cancelled")]);
  });
});
