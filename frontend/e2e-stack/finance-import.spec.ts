import type { Page } from "@playwright/test";
import { createBook, createEntry, dialog, expectStatement, october, place, statement } from "./finance";
import { button, expect, get, heading, region, send, signUpOwner, test, type Schemas } from "./test";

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
