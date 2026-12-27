import { randomInt } from "node:crypto";
import type { BrowserContext, Page } from "@playwright/test";
import {
  closedDeal,
  commissions,
  createBook,
  createEntry,
  dialog,
  expectStatement,
  october,
  place,
  statement,
  upload,
  type Book,
} from "./finance";
import { databaseDump, expirePreview, serviceLogs } from "./stack";
import { button, call, expect, get, heading, region, send, signUpOwner, test, type Schemas } from "./test";

type Line = [day: string, amount: string, id: string, description: string];

const ofx = (lines: Line[]) =>
  `OFXHEADER:100\nDATA:OFXSGML\nVERSION:102\nSECURITY:NONE\nENCODING:UTF-8\nCHARSET:NONE\nCOMPRESSION:NONE\nOLDFILEUID:NONE\nNEWFILEUID:NONE\n
<OFX><BANKMSGSRSV1><STMTTRNRS><STMTRS><CURDEF>BRL<BANKTRANLIST><DTSTART>20261001<DTEND>20261031
${lines.map(([day, amount, id, name]) => `<STMTTRN><TRNTYPE>OTHER<DTPOSTED>202610${day}<TRNAMT>${amount}<FITID>${id}<MEMO>${name}</STMTTRN>`).join("\n")}
</BANKTRANLIST></STMTRS></STMTTRNRS></BANKMSGSRSV1></OFX>`;

const october2026 = ofx([
  ["02", "3000.00", "A1", "Recebimento de venda"],
  ["08", "-500.00", "A2", "Transferencia para o titular"],
  ["09", "-700.00", "A3", "Outra transferencia"],
  ["12", "-80.00", "A4", "Anuncio em portal"],
  ["15", "-45.00", "A5", "Cafe com cliente"],
]);

async function choose(page: Page, name: string, content: string | Buffer) {
  await page.getByLabel("Arquivo do extrato").and(page.locator("input")).setInputFiles({
    name,
    mimeType: "application/octet-stream",
    buffer: Buffer.from(content),
  });
  await button(page, /^Continuar|^Enviar/).click();
}

const line = (page: Page, description: string) => page.getByRole("row").filter({ hasText: description });
const category = (page: Page, description: string) => page.getByRole("combobox", { name: new RegExp(`^Categoria de ${description},`) });

test("a statement is imported once, reconciled with the personal book, and no total changes by itself", async ({ page, context }) => {
  test.setTimeout(180_000);
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const personal = await createBook(context, "Pessoal", "personal");
  await send(context, "POST", `/finance/books/${company.id}/accounts`, { name: "Conta Exemplo" });
  await createEntry(context, company, { category: "Marketing", date: "2026-10-14", amount: 4_500, description: "Café já lançado" });
  await createEntry(context, personal, { category: "Outras receitas", date: "2026-10-10", amount: 50_000, description: "Veio da empresa" });
  const count = async (id: string) =>
    (await get<Schemas["EntryDto"][]>(context, `/finance/books/${id}/entries?year=2026&per_page=100`)).length;

  await test.step("the preview writes nothing, leaves out what looks repeated and asks for the categories", async () => {
    await page.goto(place("/importar", company));
    await choose(page, "outubro.ofx", october2026);
    await expect(heading(page, "Confira o que vai entrar", 2)).toBeVisible();
    await expect(line(page, "Cafe com cliente")).toContainText("Parece repetida");
    await expect(line(page, "Cafe com cliente")).toContainText("Café já lançado");
    await expect(line(page, "Cafe com cliente").getByRole("checkbox")).not.toBeChecked();
    await button(page, "Importar 4 lançamentos").click();
    await expect(page.getByText("Falta a categoria de 4 linhas.")).toBeVisible();
    expect(await count(company.id)).toBe(1);

    await category(page, "Recebimento de venda").selectOption("Vendas diretas");
    await category(page, "Transferencia para o titular").selectOption("Retiradas dos sócios");
    await category(page, "Outra transferencia").selectOption("Retiradas dos sócios");
    await category(page, "Anuncio em portal").selectOption("Marketing");
    await expect(region(page, "Resumo da importação")).toContainText(/entradas R\$\s3\.000,00.*saídas R\$\s1\.280,00/);
    await button(page, "Importar 4 lançamentos").click();
    await expect(heading(page, "Importação concluída", 2)).toBeVisible();
    await expect(page.getByText("4 lançamentos importados em Conta Exemplo.")).toBeVisible();
    expect(await count(company.id)).toBe(5);
  });

  // 3.000,00 - (80,00 + 45,00) = 2.875,00; less the two withdrawals of 1.200,00, 1.675,00.
  const same = (amount: string): [string, string] => [amount, amount];
  const imported = {
    Receitas: same("3.000,00"),
    Gastos: same("-125,00"),
    Resultado: same("2.875,00"),
    Investimentos: same("0,00"),
    Resgates: same("0,00"),
    Aportes: same("0,00"),
    Retiradas: same("-1.200,00"),
    "Saldo do mês": same("1.675,00"),
    "Saldo acumulado": same("1.675,00"),
  };

  await test.step("the same file again brings nothing new", async () => {
    await button(page, "Importar outro arquivo").click();
    await choose(page, "outubro.ofx", october2026);
    await expect(heading(page, "Confira o que vai entrar", 2)).toBeVisible();
    for (const name of ["Recebimento de venda", "Transferencia para o titular", "Outra transferencia", "Anuncio em portal"]) {
      await expect(line(page, name)).toContainText("Já importada");
      await expect(line(page, name).getByRole("checkbox")).toBeDisabled();
    }
    await expect(line(page, "Cafe com cliente")).toContainText("Parece repetida");
    await button(page, "Importar lançamentos").click();
    await expect(page.getByText("Selecione ao menos uma linha.")).toBeVisible();
    expect(await count(company.id)).toBe(5);
    await page.goto(place("", company, october));
    await expectStatement(page, "Outubro de 2026", imported);
  });

  await test.step("one withdrawal is paired with what was typed, and the other gets its missing side", async () => {
    await page.goto(place("/conciliacao", company, { ano: "2026" }));
    const totals = page.getByRole("main");
    await expect(totals).toContainText(/Retiradas da empresaR\$\s1\.200,00/);
    await expect(totals).toContainText(/Sem par \(2\)R\$\s1\.200,00/);
    await button(page, "Parear com Veio da empresa, 10/10/2026").click();
    await expect(page.getByText("Lançamentos pareados.")).toBeVisible();
    await expect(totals).toContainText(/Com parR\$\s500,00Sem par \(1\)R\$\s700,00/);
    expect(await count(personal.id)).toBe(1);

    await button(page, "Criar o lado que falta de Outra transferencia, 09/10/2026").click();
    const form = dialog(page, "Criar o lado que falta");
    await expect(form.getByLabel("Categoria", { exact: true })).toHaveValue(personal.category("Outras receitas"));
    await form.getByRole("button", { name: "Criar e parear" }).click();
    await expect(page.getByText("Tudo conciliado em 2026")).toBeVisible();
    expect(await count(personal.id)).toBe(2);

    await page.getByRole("link", { name: "Pareados (2)" }).click();
    await button(page, "Desfazer par de Transferencia para o titular, 08/10/2026").click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Desfazer par" }).click();
    await expect(page.getByText("Par desfeito.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Sem par (1)" })).toBeVisible();
    expect([await count(company.id), await count(personal.id)]).toEqual([5, 2]);
  });

  await page.goto(place("", company, october));
  await expectStatement(page, "Outubro de 2026", imported);
  await page.goto(place("", personal, october));
  await expect.poll(async () => (await statement(page, "Outubro de 2026")).Receitas).toEqual(same("1.200,00"));
});

test("a CSV of the bank says which column is which, and a value that can be read in two ways is not guessed", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  await send(context, "POST", `/finance/books/${company.id}/accounts`, { name: "Conta Exemplo" });
  const csv = "Data;Histórico;Crédito;Débito\n05/10/2026;Comissão de Março;1.234,56;\n06/10/2026;Anúncio;;99,90\n07/10/2026;Ambíguo;1.234;\n";
  await page.goto(place("/importar", company));
  await choose(page, "extrato.csv", Buffer.from(csv, "latin1"));
  await expect(heading(page, "Diga o que há em cada coluna", 2)).toBeVisible();
  await page.getByRole("radio", { name: "Em duas colunas" }).click();
  for (const [label, column] of [["Data", "Coluna 1: Data"], ["Descrição", "Coluna 2: Histórico"], ["Entradas", "Coluna 3: Crédito"], ["Saídas", "Coluna 4: Débito"]]) {
    await page.getByRole("combobox", { name: new RegExp(label) }).selectOption(column);
  }
  await expect(page.getByText(/^05\/10\/2026 · Comissão de Março · .*1\.234,56$/)).toBeVisible();
  await button(page, /^Continuar|^Enviar/).click();
  await expect(line(page, "Ambíguo")).toContainText("Com erro");
  await expect(line(page, "Ambíguo").getByRole("checkbox")).toBeDisabled();
  await category(page, "Comissão de Março").selectOption("Vendas diretas");
  await category(page, "Anúncio").selectOption("Marketing");
  await button(page, "Importar 2 lançamentos").click();
  await expect(page.getByText("2 lançamentos importados em Conta Exemplo.")).toBeVisible();
  const entries = await get<Schemas["EntryDto"][]>(context, `/finance/books/${company.id}/entries?year=2026&month=10`);
  expect(entries.map(({ description, amount, group }) => `${description} ${amount} ${group}`).sort()).toEqual([
    "Anúncio 9990 expense",
    "Comissão de Março 123456 income",
  ]);
});

const createAccount = async (context: BrowserContext, book: Book) =>
  (await send<Schemas["AccountDto"]>(context, "POST", `/finance/books/${book.id}/accounts`, { name: "Conta Exemplo" })).id;
const entriesOf = (context: BrowserContext, book: Book) =>
  get<Schemas["EntryDto"][]>(context, `/finance/books/${book.id}/entries?year=2026&per_page=100`);
const descriptions = async (context: BrowserContext, book: Book) =>
  (await entriesOf(context, book)).map(({ description }) => description).sort();

async function openPreview(page: Page, book: Book, lines: Line[]) {
  await page.goto(place("/importar", book));
  await choose(page, "outubro.ofx", ofx(lines));
  await expect(heading(page, "Confira o que vai entrar", 2)).toBeVisible();
}

const sale: Line = ["02", "3000.00", "A1", "Recebimento de venda"];
const ad: Line = ["12", "-80.00", "A4", "Anuncio em portal"];
const coffee: Line = ["15", "-45.00", "A5", "Cafe com cliente"];

test("lines that entered in another tab stop the whole import, and only what is left enters", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  await createAccount(context, company);
  const other = await context.newPage();
  await openPreview(page, company, [sale, ad]);
  await openPreview(other, company, [sale, ad, coffee]);
  for (const tab of [page, other]) {
    await category(tab, sale[3]).selectOption("Vendas diretas");
    await category(tab, ad[3]).selectOption("Marketing");
  }
  await category(other, coffee[3]).selectOption("Marketing");
  await button(page, "Importar 2 lançamentos").click();
  await expect(page.getByText("2 lançamentos importados em Conta Exemplo.")).toBeVisible();

  await button(other, "Importar 3 lançamentos").click();
  await expect(other.getByText("2 linhas mudaram de situação. Confira e importe de novo.")).toBeVisible();
  for (const name of [sale[3], ad[3]]) await expect(line(other, name)).toContainText("Já importada");
  expect(await descriptions(context, company)).toEqual([ad[3], sale[3]]);

  await button(other, "Importar 1 lançamento").click();
  await expect(other.getByText("1 lançamento importado em Conta Exemplo.")).toBeVisible();
  await expect(other.getByText("2 linhas ficaram de fora: 2 já importadas.")).toBeVisible();
  expect(await descriptions(context, company)).toEqual([ad[3], coffee[3], sale[3]]);
});

test("the second time, what was left out of the file starts out again, and only what is missing enters", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  await createAccount(context, company);
  const rent: Line = ["10", "2500.00", "R1", "Aluguel de terceiro"];
  const later: Line = ["20", "-60.00", "A6", "Placa nova"];
  const lost = page.getByText(/^Se você já tinha começado a conferir/);

  await openPreview(page, company, [sale, rent, coffee]);
  await expect(lost).toHaveCount(0);
  await line(page, rent[3]).getByRole("checkbox").click();
  await page.reload();
  await expect(lost).toBeVisible();
  await expect(line(page, rent[3]).getByRole("checkbox")).toBeChecked();
  await line(page, rent[3]).getByRole("checkbox").click();
  await category(page, sale[3]).selectOption("Vendas diretas");
  await category(page, coffee[3]).selectOption("Marketing");
  await button(page, "Importar 2 lançamentos").click();
  await expect(page.getByText("2 lançamentos importados em Conta Exemplo.")).toBeVisible();

  await openPreview(page, company, [sale, rent, coffee, later]);
  await expect(page.getByText(/A Nova de 02\/10\/2026 a 15\/10\/2026 começa desmarcada/)).toBeVisible();
  await expect(line(page, rent[3])).toContainText("Nova");
  await expect(line(page, rent[3]).getByRole("checkbox")).not.toBeChecked();
  await expect(line(page, later[3]).getByRole("checkbox")).toBeChecked();
  await category(page, later[3]).selectOption("Marketing");
  await button(page, "Importar 1 lançamento").click();
  await expect(page.getByText("1 lançamento importado em Conta Exemplo.")).toBeVisible();
  expect(await descriptions(context, company)).toEqual([coffee[3], later[3], sale[3]]);
});

test("an import whose answer got lost is confirmed again and enters once", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  await createAccount(context, company);
  await openPreview(page, company, [sale, ad]);
  await category(page, sale[3]).selectOption("Vendas diretas");
  await category(page, ad[3]).selectOption("Marketing");
  await page.route("**/confirmation", async (route) => {
    await route.fetch();
    await route.abort();
  }, { times: 1 });
  await button(page, "Importar 2 lançamentos").click();
  await expect(page.getByText("Não deu para confirmar se o extrato foi importado. Verifique sua conexão e toque de novo em Importar, sem enviar o arquivo outra vez: nada entra duas vezes.")).toBeVisible();
  expect(await descriptions(context, company)).toEqual([ad[3], sale[3]]);
  await button(page, "Importar 2 lançamentos").click();
  await expect(page.getByText("2 lançamentos importados em Conta Exemplo.")).toBeVisible();
  expect(await descriptions(context, company)).toEqual([ad[3], sale[3]]);
});

test("a preview past its 24 hours records nothing, and what was left out of a file is not kept", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const account = await createAccount(context, company);
  const mark = randomInt(100_000_000, 1_000_000_000);
  const kept: Line = ["12", "-80.00", "A4", `Anuncio ${mark}`];
  const leftOut: Line = ["15", "-45.00", "A5", `Particular ${mark}`];
  const expired = page.getByText("Esta prévia não está mais disponível. Envie o arquivo de novo.");
  await openPreview(page, company, [kept, leftOut]);
  await expect(page).toHaveURL(/importacao=/);
  const address = page.url();
  const id = new URL(address).searchParams.get("importacao");
  if (!id) throw new Error("the address has no import");
  await category(page, kept[3]).selectOption("Marketing");
  await line(page, leftOut[3]).getByRole("checkbox").click();
  expirePreview(id);
  await button(page, "Importar 1 lançamento").click();
  await expect(expired).toBeVisible();
  await page.goto(address);
  await expect(expired).toBeVisible();
  expect(await entriesOf(context, company)).toEqual([]);

  const bankNumber = `conta-${mark}`;
  const notChosen = `Reservado ${mark}`;
  const file = ofx([kept, ["15", "-45.00", "A5", notChosen]]).replace("<BANKTRANLIST>", `<BANKACCTFROM><ACCTID>${bankNumber}</BANKACCTFROM><BANKTRANLIST>`);
  const again = await previewOf(context, company, account, file);
  const chosen = { number: 1, situation: "new" as const, category: company.category("Marketing") };
  expect((await confirm(context, company, again.id, [chosen])).status).toBe(200);
  const dump = databaseDump();
  expect([kept[3], notChosen, bankNumber].map((text) => dump.includes(text))).toEqual([true, false, false]);
  for (const service of ["api", "web", "caddy", "postgres"]) expect(serviceLogs(service)).not.toContain(String(mark));
});

async function previewOf(context: BrowserContext, book: Book, account: string, content: string) {
  const response = await upload(context, book.id, account, content);
  expect(response.status(), await response.text()).toBe(201);
  const { data } = (await response.json()) as Schemas["RegisteredStatementResponse"];
  if (!data.import) throw new Error("no preview");
  return data.import;
}

const confirm = (context: BrowserContext, book: Book, id: string, lines: Schemas["ChosenLineBody"][]) =>
  call(context, "POST", `/finance/books/${book.id}/statement-imports/${id}/confirmation`, { lines });

test("an entry explains one line of the file, and the identifier of the bank alone says nothing", async ({ context }) => {
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const account = await createAccount(context, company);
  const marketing = company.category("Marketing");
  await createEntry(context, company, { category: "Marketing", date: "2026-10-10", amount: 1_000, description: "Café digitado" });
  const read = (lines: Line[]) => previewOf(context, company, account, ofx(lines));
  const situations = async (lines: Line[]) => (await read(lines)).lines.map(({ situation }) => situation);

  const twoEqual: Line[] = [["10", "-10.00", "B1", "Cafe"], ["10", "-10.00", "B2", "Cafe"]];
  const { id, lines } = await read(twoEqual);
  expect(lines.map(({ situation }) => situation).sort()).toEqual(["new", "similar"]);
  const chosen = lines.filter(({ situation }) => situation === "new");
  const body = chosen.map(({ number, situation }) => ({ number, situation, category: marketing }));
  expect((await confirm(context, company, id, body)).status).toBe(200);
  expect(await entriesOf(context, company)).toHaveLength(2);
  expect((await situations(twoEqual)).sort()).toEqual(["already_imported", "similar"]);

  const bankId = twoEqual[chosen[0].number - 1][2];
  expect(await situations([["10", "-12.00", bankId, "Cafe"], ["20", "-10.00", bankId, "Cafe"], ["10", "10.00", bankId, "Estorno"]])).toEqual(["new", "new", "new"]);
  expect(await situations([["13", "-10.00", "C1", "Cafe"]])).toEqual(["similar"]);
  expect(await situations([["14", "-10.00", "C1", "Cafe"]])).toEqual(["new"]);
});

test("two previews of one file confirmed at the same time enter once", async ({ context }) => {
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const account = await createAccount(context, company);
  for (const round of [1, 2, 3]) {
    const file = ofx([["05", `-${round}0.00`, `D${round}`, "Placa"], ["06", `-${round}5.00`, `E${round}`, "Faixa"]]);
    const first = await previewOf(context, company, account, file);
    const second = await previewOf(context, company, account, file);
    const lines = [1, 2].map((number) => ({ number, situation: "new" as const, category: company.category("Marketing") }));
    // Two, because a person confirms at most two statements at the same time.
    const answers = await Promise.all([first, second].map(({ id }) => confirm(context, company, id, lines)));
    const statuses = answers.map(({ status }) => status);
    expect(statuses).toEqual(statuses[0] === 200 ? [200, 409] : [409, 200]);
    const again = await Promise.all([first, first].map(({ id }) => confirm(context, company, id, lines)));
    expect(again.map(({ status }) => status)).toEqual([statuses[0], statuses[0]]);
    expect(await entriesOf(context, company)).toHaveLength(2 * round);
  }
});

test("an entry paired in another tab, or by two requests at once, gets one pair", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const personal = await createBook(context, "Pessoal", "personal");
  const withdraw = (description: string, amount: number) =>
    createEntry(context, company, { category: "Retiradas dos sócios", date: "2026-10-08", amount, description });
  const receive = (description: string, amount: number) =>
    createEntry(context, personal, { category: "Outras receitas", date: "2026-10-10", amount, description });
  await withdraw("Saque um", 50_000);
  await withdraw("Saque dois", 50_000);
  await receive("Veio da empresa", 50_000);

  const other = await context.newPage();
  const row = (tab: Page, description: string) => tab.getByRole("listitem").filter({ hasText: description });
  const pair = (tab: Page, description: string) =>
    row(tab, description).getByRole("button", { name: "Parear com Veio da empresa, 10/10/2026" });
  for (const tab of [page, other]) await tab.goto(place("/conciliacao", company, { ano: "2026" }));
  await expect(pair(other, "Saque dois")).toBeVisible();
  await pair(page, "Saque um").click();
  await expect(page.getByText("Lançamentos pareados.")).toBeVisible();
  await pair(other, "Saque dois").click();
  await expect(other.getByText("Este lançamento já tem par.")).toBeVisible();
  await expect(other.getByRole("main")).toContainText(/Com parR\$\s500,00Sem par \(1\)R\$\s500,00/);
  await expect(row(other, "Saque dois")).toContainText("Nenhum lançamento parecido no livro pessoal.");

  const income = await receive("Outra entrada", 70_000);
  const out = [await withdraw("Saque três", 70_000), await withdraw("Saque quatro", 70_000)];
  const side = (book: Book, { id, version }: Schemas["EntryDto"]) => ({ book: book.id, id, version });
  const answers = await Promise.all(
    out.map((entry) => call(context, "POST", "/finance/pairs", { entry: side(company, entry), counterpart: side(personal, income) })),
  );
  expect(answers.map(({ status }) => status).sort()).toEqual([201, 409]);
  const paired = await get<Schemas["ReconciledEntryDto"][]>(context, `/finance/reconciliation?company_book=${company.id}&personal_book=${personal.id}&year=2026&paired=true`);
  expect(paired.map(({ counterpart }) => counterpart?.entry.description).sort()).toEqual(["Outra entrada", "Veio da empresa"]);
  expect([(await entriesOf(context, company)).length, (await entriesOf(context, personal)).length]).toEqual([4, 2]);
});

test("a commission settled by the statement of the wrong account is undone, and settled by the right one, always as one income", async ({ page, context }) => {
  test.setTimeout(180_000);
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const account = async (name: string) =>
    (await send<Schemas["AccountDto"]>(context, "POST", `/finance/books/${company.id}/accounts`, { name })).id;
  const wrong = await account("Conta errada");
  const right = await account("Conta certa");
  await closedDeal(context, 1_000_000);
  const [{ id: commission }] = await commissions(context, "to_review");
  await send(context, "POST", `/finance/commissions/${commission}/confirmation`, {
    book: company.id,
    category: company.category("Vendas diretas"),
    amount: 1_000_000,
    date: "2026-11-30",
    installments: 1,
  });
  const [{ id, description }] = await entriesOf(context, company);
  const stored = async () =>
    (await entriesOf(context, company)).map((entry) => [entry.id, entry.status, entry.date, entry.account?.id ?? null]);
  const waiting = [[id, "pending", "2026-11-30", null]];
  expect(await stored()).toEqual(waiting);

  const inWrong: Line = ["20", "10000.00", "P1", "Pix recebido"];
  const inRight: Line = ["21", "10000.00", "P2", "Pix da venda"];
  const suggested = async (accountId: string, received: Line) => {
    const [{ situation, similar }] = (await previewOf(context, company, accountId, ofx([received]))).lines;
    return [situation, similar?.kind, similar?.id];
  };
  const settle = async (name: string, received: Line) => {
    const [day, , , text] = received;
    await page.goto(place("/importar", company));
    await page.getByLabel("Conta bancária").selectOption(name);
    await choose(page, "outubro.ofx", ofx([received]));
    const question = page.getByRole("radiogroup", { name: new RegExp(`^O que fazer com .*${text}`) });
    await expect(question.getByRole("radio", { name: "Deixar de fora" })).toBeChecked();
    await question.getByRole("radio", { name: "É esta comissão" }).click();
    await expect(page.getByText(`passa a Efetivado em ${day}/10/2026, em ${name}. Nenhuma receita nova é criada.`)).toBeVisible();
    await button(page, "Efetivar 1 comissão").click();
    await expect(heading(page, "Importação concluída", 2)).toBeVisible();
    await expect(page.getByText(`1 comissão efetivada em ${name}.`)).toBeVisible();
    await expect(page.getByRole("listitem").filter({ hasText: `${description}: 30/11/2026` })).toBeVisible();
  };

  await test.step("the line of the wrong account settles it, and the same file offers it no more", async () => {
    await settle("Conta errada", inWrong);
    expect(await stored()).toEqual([[id, "settled", "2026-10-20", wrong]]);
    expect((await suggested(wrong, inWrong))[0]).toBe("already_imported");
  });

  await test.step("undone, it waits again with the planned date and no account", async () => {
    await page.goto(place("/lancamentos", company, october));
    await button(page, description).click();
    const form = dialog(page, "Editar lançamento");
    await expect(form.getByLabel("Conta ou cartão")).toHaveValue(new RegExp(wrong));
    await form.getByRole("radio", { name: "Aguardando" }).click();
    await expect(form.getByLabel("Conta ou cartão")).toHaveValue("");
    await expect(form.getByLabel("Data", { exact: true })).toHaveValue("");
    await form.getByLabel("Data", { exact: true }).fill("2026-11-30");
    await form.getByRole("button", { name: "Salvar", exact: true }).click();
    await expect(page.getByText("Lançamento salvo em novembro de 2026.")).toBeVisible();
    expect(await stored()).toEqual(waiting);
    // The line that had settled it was let go with it.
    expect(await suggested(wrong, inWrong)).toEqual(["similar", "awaited_commission", id]);
    expect(await suggested(right, inRight)).toEqual(["similar", "awaited_commission", id]);
  });

  await test.step("the line of the right account settles the same commission", async () => {
    await settle("Conta certa", inRight);
    expect(await stored()).toEqual([[id, "settled", "2026-10-21", right]]);
    await page.goto(place("", company, october));
    await expect.poll(async () => (await statement(page, "Outubro de 2026")).Receitas).toEqual(["10.000,00", "10.000,00"]);
  });
});

test("an expense typed before is settled by its line, and by the same line again after it waited, always as one entry", async ({ page, context }) => {
  test.setTimeout(120_000);
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const account = await createAccount(context, company);
  const { id } = await createEntry(context, company, {
    category: "Marketing",
    date: "2026-10-14",
    amount: 20_000,
    description: "Anúncio digitado",
    status: "pending",
  });
  const stored = async () => {
    const entries = await entriesOf(context, company);
    return entries.map((entry) => [entry.id, entry.status, entry.date, entry.account?.id ?? null, entry.category.name]);
  };
  const paid: Line = ["15", "-200.00", "G1", "Pagamento do anuncio"];
  const settled = [[id, "settled", "2026-10-15", account, "Marketing"]];
  const settle = async () => {
    await openPreview(page, company, [paid]);
    const question = page.getByRole("radiogroup", { name: /^O que fazer com Pagamento do anuncio,/ });
    await expect(question.getByRole("radio", { name: "Deixar de fora" })).toBeChecked();
    await question.getByRole("radio", { name: "É este lançamento" }).click();
    await button(page, "Efetivar 1 lançamento").click();
    await expect(page.getByText("1 lançamento efetivado em Conta Exemplo.")).toBeVisible();
    expect(await stored()).toEqual(settled);
  };
  await settle();
  expect((await previewOf(context, company, account, ofx([paid]))).lines[0].situation).toBe("already_imported");

  await page.goto(place("/lancamentos", company, october));
  await button(page, "Anúncio digitado").click();
  const form = dialog(page, "Editar lançamento");
  await form.getByRole("radio", { name: "Aguardando" }).click();
  // Far from the line: the line still knows its entry.
  await form.getByLabel("Data", { exact: true }).fill("2026-11-30");
  await form.getByRole("button", { name: "Salvar", exact: true }).click();
  await expect(page.getByText("Lançamento salvo em novembro de 2026.")).toBeVisible();
  await settle();
});

test("a commission that came with another amount is chosen in its line, again after it changed in another tab, and is one income", async ({ page, context }) => {
  test.setTimeout(180_000);
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const account = await createAccount(context, company);
  await closedDeal(context, 1_000_000);
  const [{ id: commission }] = await commissions(context, "to_review");
  await send(context, "POST", `/finance/commissions/${commission}/confirmation`, {
    book: company.id,
    category: company.category("Vendas diretas"),
    amount: 1_000_000,
    date: "2026-11-30",
    installments: 2,
  });
  const stored = async () =>
    (await entriesOf(context, company))
      .map((entry) => [entry.date, entry.status, entry.amount, entry.account?.id ?? null])
      .sort(([one], [other]) => String(one).localeCompare(String(other)));
  const next = ["2026-12-30", "pending", 500_000, null];
  expect(await stored()).toEqual([["2026-11-30", "pending", 500_000, null], next]);
  const { description } = (await entriesOf(context, company)).find(({ date }) => date === "2026-11-30")!;

  const received: Line = ["20", "4750.00", "P1", "Pix recebido"];
  const file: Line[] = [received, ad];
  const confirmBoth = button(page, "Importar 1 lançamento e efetivar 1 comissão");
  const pick = async (expected: string, difference: string) => {
    await button(page, /^É uma comissão, com outro valor: Pix recebido,/).click();
    const sheet = dialog(page, "Escolher a comissão");
    await expect(sheet.getByRole("radio")).toHaveCount(2);
    const first = sheet.getByRole("radio", { name: /Prevista para 30\/11\/2026/ });
    await expect(sheet.getByText(new RegExp(`^Prevista para 30/11/2026, R\\$\\s${expected}$`))).toBeVisible();
    await first.click();
    await sheet.getByRole("button", { name: "Usar esta comissão" }).click();
    await expect(sheet).toHaveCount(0);
    await expect(line(page, received[3])).toContainText(
      new RegExp(`Esperado R\\$\\s${expected}\\. Entrou R\\$\\s4\\.750,00\\. Diferença de R\\$\\s${difference} a menos\\.`),
    );
  };

  await test.step("the system suggests nothing, and the person chooses among the ones that wait", async () => {
    await openPreview(page, company, file);
    await expect(line(page, received[3])).toContainText("Nova");
    await category(page, ad[3]).selectOption("Marketing");
    await pick("5\\.000,00", "250,00");
    await expect(category(page, received[3])).toHaveCount(0);
  });

  await test.step("changed in another tab, it is refused whole, and only that choice is made again", async () => {
    const other = await context.newPage();
    await other.goto(place("/lancamentos", company, { ano: "2026", mes: "11" }));
    await other.getByRole("row").filter({ hasText: "30/11/2026" }).getByRole("button", { name: new RegExp(`^${description.replace(/[()]/g, "\\$&")}`) }).click();
    const form = dialog(other, "Editar lançamento");
    await form.getByLabel("Valor em reais").fill("4800,00");
    await form.getByRole("button", { name: "Salvar", exact: true }).click();
    await expect(form).toHaveCount(0);
    const changed = [["2026-11-30", "pending", 480_000, null], next];
    await expect.poll(stored).toEqual(changed);
    await other.close();

    const refusal = page.waitForResponse((response) => response.url().endsWith("/confirmation"));
    await confirmBoth.click();
    const response = await refusal;
    expect([response.status(), (await response.json()).error.code]).toEqual([409, "commission_changed"]);
    await expect(page.getByText(/^Nada foi importado: uma comissão que você escolheu mudou no livro\./)).toBeVisible();
    await expect(line(page, received[3]).getByRole("checkbox")).not.toBeChecked();
    expect(await stored()).toEqual(changed);
    await page.getByRole("radio", { name: "Todas 2" }).click();
    await expect(line(page, ad[3]).getByRole("checkbox")).toBeChecked();
    await expect(category(page, ad[3])).toHaveValue(company.category("Marketing"));
    await pick("4\\.800,00", "50,00");
  });

  const settled = [["2026-10-12", "settled", 8_000, account], ["2026-10-20", "settled", 475_000, account], next];
  await test.step("it takes the amount, the day and the account of the line, and the result keeps the expected one", async () => {
    await confirmBoth.click();
    await expect(heading(page, "Importação concluída", 2)).toBeVisible();
    await expect(page.getByText("1 lançamento importado e 1 comissão efetivada em Conta Exemplo.")).toBeVisible();
    await expect(page.getByText("Entrou com outro valor:")).toBeVisible();
    await expect(page.getByRole("listitem").filter({ hasText: /Esperado R\$\s4\.800,00\. Entrou R\$\s4\.750,00\./ })).toBeVisible();
    await expect(page.getByRole("listitem").filter({ hasText: `${description}: 30/11/2026` })).toBeVisible();
    expect(await stored()).toEqual(settled);
  });

  await test.step("Confirmadas shows what came in beside what was confirmed", async () => {
    await page.goto("/financeiro/comissoes?ver=confirmadas");
    const list = region(page, "Confirmadas");
    await expect(list.getByText("1 de 2 recebidas")).toBeVisible();
    await expect(list).toContainText(/R\$\s10\.000,00/);
    await expect(list).toContainText(/Recebido:.*R\$\s4\.750,00/);
  });

  await test.step("the same file brings nothing again, and the month has one income", async () => {
    await openPreview(page, company, file);
    for (const [, , , name] of file) {
      await expect(line(page, name)).toContainText("Já importada");
      await expect(line(page, name).getByRole("checkbox")).toBeDisabled();
    }
    await expect(button(page, /^É uma comissão, com outro valor/)).toHaveCount(0);
    expect(await stored()).toEqual(settled);
    await page.goto(place("", company, october));
    await expect.poll(async () => (await statement(page, "Outubro de 2026")).Receitas).toEqual(["4.750,00", "4.750,00"]);
  });
});

test("an imported income that is the commission is cancelled, the commission takes its place, and the same file brings nothing again", async ({ page, context }) => {
  test.setTimeout(180_000);
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const account = await createAccount(context, company);
  await closedDeal(context, 1_000_000);
  const [{ id: commission }] = await commissions(context, "to_review");
  const stored = async () =>
    (await entriesOf(context, company))
      .map((entry) => [entry.origin, entry.status, entry.date, entry.amount, entry.account?.id ?? null])
      .sort(([one], [other]) => String(one).localeCompare(String(other)));
  const received: Line = ["20", "10000.00", "P1", "Pix recebido"];
  const incomeOfOctober = async (amount: string) => {
    await page.goto(place("", company, october));
    await expect.poll(async () => (await statement(page, "Outubro de 2026")).Receitas).toEqual([amount, amount]);
  };

  await test.step("the money enters by the statement before the commission is reviewed", async () => {
    await openPreview(page, company, [received]);
    await expect(line(page, received[3])).toContainText("Nova");
    await category(page, received[3]).selectOption("Vendas diretas");
    await button(page, "Importar 1 lançamento").click();
    await expect(page.getByText("1 lançamento importado em Conta Exemplo.")).toBeVisible();
    expect(await stored()).toEqual([["statement", "settled", "2026-10-20", 1_000_000, account]]);
  });

  const review = dialog(page, "Revisar comissão");
  const steps = review.getByRole("group", { name: "Para não contar duas vezes" });
  await test.step("the commission finds it, saves nothing and says to cancel it", async () => {
    await page.goto("/financeiro/comissoes");
    await button(page, "Revisar Casa Inventada · Bia Inventada").click();
    await expect(review.getByLabel("Categoria")).toHaveValue(company.category("Vendas diretas"));
    await review.getByLabel("Data", { exact: true }).fill("2026-11-30");
    await review.getByRole("button", { name: "Confirmar comissão" }).click();
    const question = review.getByRole("group", { name: "Este dinheiro já está no livro?" });
    await expect(question).toContainText(/já tem uma receita parecida: Pix recebido, R\$\s10\.000,00, em 20\/10\/2026\./);
    expect(await stored()).toHaveLength(1);
    await question.getByRole("button", { name: "É esta comissão" }).click();
    await expect(steps.getByRole("listitem").first()).toHaveText("Em Lançamentos, mude a situação desta receita para Cancelado.");
  });

  const cancelled = ["statement", "cancelled", "2026-10-20", 1_000_000, account];
  await test.step("cancelled on the other page, the way back still has the steps, and the commission is confirmed", async () => {
    await steps.getByRole("link", { name: "Ver receitas do mês" }).click();
    await expect(page).toHaveURL(/\/financeiro\/lancamentos\?/);
    await button(page, received[3]).click();
    const form = dialog(page, "Editar lançamento");
    await form.getByRole("radio", { name: "Cancelado" }).click();
    await form.getByRole("button", { name: "Salvar", exact: true }).click();
    await expect(page.getByText("Lançamento salvo.")).toBeVisible();
    expect(await stored()).toEqual([cancelled]);

    await page.goBack();
    await expect(steps).toBeVisible();
    await review.getByLabel("Data", { exact: true }).fill("2026-10-20");
    await review.getByRole("button", { name: "Confirmar comissão" }).click();
    await expect(
      page.getByText(/^Comissão confirmada\. Agora, em Lançamentos, .* na parcela de R\$\s10\.000,00, com a data 20\/10\/2026\.$/),
    ).toBeVisible();
    await expect(review).toHaveCount(0);
    expect(await stored()).toEqual([["commission", "pending", "2026-10-20", 1_000_000, null], cancelled]);
  });

  const settled = [["commission", "settled", "2026-10-20", 1_000_000, null], cancelled];
  await test.step("the installment is settled as the last step says, and the month has one income", async () => {
    await page.goto(place("/lancamentos", company, { comissao: commission }));
    await button(page, /^Marcar como efetivado/).click();
    await dialog(page, "Marcar como efetivado").getByRole("button", { name: "Marcar como efetivado" }).click();
    await expect(page.getByText("Lançamento efetivado.")).toBeVisible();
    expect(await stored()).toEqual(settled);
    await incomeOfOctober("10.000,00");
  });

  await test.step("the same file again brings nothing", async () => {
    await openPreview(page, company, [received]);
    await expect(line(page, received[3])).toContainText("Já importada");
    await expect(line(page, received[3]).getByRole("checkbox")).toBeDisabled();
    expect(await stored()).toEqual(settled);
    await incomeOfOctober("10.000,00");
  });
});

test("an import is undone whole, and its file enters again", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  await send(context, "POST", `/finance/books/${company.id}/accounts`, { name: "Conta Exemplo" });
  const statuses = async () =>
    (await get<Schemas["EntryDto"][]>(context, `/finance/books/${company.id}/entries?year=2026&per_page=100`)).map(({ status }) => status).sort();
  const file = ofx([["12", "-80.00", "A4", "Anuncio em portal"]]);
  const importFile = async () => {
    await choose(page, "outubro.ofx", file);
    await category(page, "Anuncio em portal").selectOption("Marketing");
    await button(page, "Importar 1 lançamento").click();
    await expect(heading(page, "Importação concluída", 2)).toBeVisible();
    await button(page, "Importar outro arquivo").click();
  };
  await page.goto(place("/importar", company));
  await importFile();
  await page.getByRole("button", { name: /^Desfazer importação de Conta Exemplo/ }).click();
  await dialog(page, "Desfazer importação").getByRole("button", { name: "Desfazer importação" }).click();
  await expect(page.getByText("Importação desfeita.")).toBeVisible();
  await expect(page.getByText(/^Desfeita em/)).toBeVisible();
  expect(await statuses()).toEqual(["cancelled"]);
  await importFile();
  expect(await statuses()).toEqual(["cancelled", "settled"]);
});
