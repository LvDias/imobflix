import type { Page } from "@playwright/test";
import { addEntry, createBook, createEntry, dialog, expectStatement, october, place, readBook, statement, type Book } from "./finance";
import { button, expect, get, heading, region, send, signUpOwner, test, type Schemas } from "./test";

async function createBookOnScreen(page: Page, kind: string, name: string) {
  const form = dialog(page, "Criar livro");
  await form.getByRole("radio", { name: kind }).click();
  await expect(form.getByLabel("Nome do livro")).toHaveValue(name);
  await form.getByRole("button", { name: "Criar livro" }).click();
  await expect(page.getByText("Livro criado.").first()).toBeVisible();
  await expect(page.getByText("Este livro ainda está vazio")).toBeVisible();
}

/**
 * Worked out by hand. Company, October: sale 10.000,00; expenses 333,34 (1/3) + 150,00 + 600,00 + 100,00 + 120,00 = 1.303,34.
 * Balance 8.696,66 + 150,00 - 2.000,00 = 6.846,66, on top of the 1.000,00 of the year. The 100,00 on the card stays pending.
 */
const companyOctober: Record<string, [string, string]> = {
  Receitas: ["10.000,00", "10.000,00"],
  Gastos: ["-1.303,34", "-1.203,34"],
  Resultado: ["8.696,66", "8.796,66"],
  Investimentos: ["0,00", "0,00"],
  Resgates: ["0,00", "0,00"],
  Aportes: ["150,00", "150,00"],
  Retiradas: ["-2.000,00", "-2.000,00"],
  "Saldo do mês": ["6.846,66", "6.946,66"],
  "Saldo acumulado": ["7.846,66", "7.946,66"],
};

/** The two installments of 333,33 left fall in November and December. */
const companyYear: Record<string, [string, string]> = {
  Receitas: ["10.000,00", "10.000,00"],
  Gastos: ["-1.970,00", "-1.203,34"],
  Resultado: ["8.030,00", "8.796,66"],
  Investimentos: ["0,00", "0,00"],
  Resgates: ["0,00", "0,00"],
  Aportes: ["150,00", "150,00"],
  Retiradas: ["-2.000,00", "-2.000,00"],
  "Saldo do ano": ["6.180,00", "6.946,66"],
  "Saldo no fim do ano": ["7.180,00", "7.946,66"],
};

test("both books are kept on the screens, and every total matches the count by hand", async ({ page, context }) => {
  test.setTimeout(240_000);
  await signUpOwner(context, "Ana");
  let company!: Book;
  let personal!: Book;

  await test.step("the owner creates the two books, an account, a card and the opening balance", async () => {
    await page.goto("/financeiro");
    await page.getByRole("link", { name: "Criar livro" }).click();
    await createBookOnScreen(page, "Empresa (PJ)", "Empresa");
    await page.goto("/financeiro/ajustes?secao=livros&novo=1");
    await createBookOnScreen(page, "Pessoal (PF)", "Pessoal");
    const books = await get<Schemas["BookDto"][]>(context, "/finance/books");
    expect(books.map(({ name, kind }) => `${name} ${kind}`).sort()).toEqual(["Empresa business", "Pessoal personal"]);
    company = await readBook(context, books.find(({ kind }) => kind === "business")!);
    personal = await readBook(context, books.find(({ kind }) => kind === "personal")!);

    await page.goto(place("/ajustes", company, { secao: "contas" }));
    await button(page, "Nova conta bancária").click();
    await dialog(page, "Nova conta bancária").getByLabel("Nome da conta bancária").fill("Conta Exemplo");
    await button(page, "Salvar").click();
    await expect(button(page, "Conta Exemplo")).toBeVisible();

    await page.goto(place("/ajustes", company, { secao: "cartoes" }));
    await button(page, "Novo cartão").click();
    const card = dialog(page, "Novo cartão");
    await card.getByLabel("Nome do cartão").fill("Cartão Azul");
    await card.getByLabel("Limite em reais").fill("5.000,00");
    await card.getByLabel("Dia do fechamento").fill("5");
    await card.getByLabel("Dia do vencimento").fill("12");
    await button(page, "Salvar").click();
    await expect(button(page, "Cartão Azul")).toBeVisible();

    await page.goto(place("/ajustes", company, { secao: "saldo-inicial" }));
    await button(page, "Informar saldo de outro ano").click();
    const opening = dialog(page, "Saldo inicial de outro ano");
    await opening.getByLabel("Ano", { exact: true }).fill("2026");
    await opening.getByLabel("Valor em reais").fill("1.000,00");
    await button(page, "Salvar").click();
    await expect(page.getByText("Saldo inicial salvo.")).toBeVisible();
  });

  await test.step("a sale, an expense in three installments and two purchases on the card", async () => {
    await page.goto(place("/lancamentos", company, october));
    await addEntry(page, { type: "Receita", amount: "10.000,00", description: "Venda da casa", category: "Vendas diretas", date: "2026-10-01", source: "Conta Exemplo" });
    await addEntry(page, { amount: "1.000,00", description: "Computador", category: "Administrativo", date: "2026-10-31", installments: "3" });
    await addEntry(page, { amount: "600,00", description: "Anúncio antes do fechamento", category: "Marketing", date: "2026-10-05", source: "Cartão Azul" });
    await addEntry(page, { amount: "100,00", description: "Anúncio depois do fechamento", category: "Marketing", date: "2026-10-06", source: "Cartão Azul" });
    const parts = await get<Schemas["EntryDto"][]>(context, `/finance/books/${company.id}/entries?year=2026&text=Computador`);
    expect(parts.map(({ date, amount, status, description }) => [date, amount, status, description]).sort()).toEqual([
      ["2026-10-31", 33_334, "settled", "Computador (1/3)"],
      ["2026-11-30", 33_333, "pending", "Computador (2/3)"],
      ["2026-12-31", 33_333, "pending", "Computador (3/3)"],
    ]);
  });

  await test.step("a withdrawal is recorded once and shows in both books", async () => {
    await button(page, "Mais ações").click();
    await button(page, "Transferência entre livros").click();
    const form = dialog(page, "Transferência entre livros");
    await form.getByLabel("Valor em reais").fill("2.000,00");
    await form.getByLabel("Data", { exact: true }).fill("2026-10-07");
    await button(page, "Continuar").click();
    await expect(form.getByLabel("Categoria em Empresa")).toHaveValue(company.category("Retiradas dos sócios"));
    await expect(form.getByLabel("Categoria em Pessoal")).toHaveValue(personal.category("Outras receitas"));
    await expect(form.getByText(/^Sai R\$\s2\.000,00 de Empresa \(Retirada\) e entra em Pessoal \(Receita\)\.$/)).toBeVisible();
    await button(page, "Salvar").click();
    await expect(page.getByText("Transferência registrada.")).toBeVisible();
    await expect(button(page, "Retirada para Pessoal")).toBeVisible();
  });

  await test.step("a company expense paid with personal money enters both books in one action", async () => {
    await button(page, "Mais ações").click();
    await button(page, "Gasto pago com dinheiro pessoal").click();
    const form = dialog(page, "Gasto pago com dinheiro pessoal");
    await form.getByLabel("Categoria do gasto").selectOption("Marketing");
    await form.getByLabel("Valor em reais").fill("150,00");
    await form.getByLabel("Descrição").fill("Placa de venda");
    await form.getByLabel("Data", { exact: true }).fill("2026-10-10");
    await button(page, "Continuar").click();
    await form.getByLabel("Livro pessoal de onde saiu (opcional)").selectOption("Pessoal");
    await expect(form.getByText("O gasto também aparece em Pessoal, na categoria Empresa.")).toBeVisible();
    await button(page, "Salvar").click();
    await expect(page.getByText("Gasto e aporte registrados.")).toBeVisible();
    await expect(button(page, "Placa de venda")).toHaveCount(2);
  });

  await test.step("the invoice that closed is paid, undone and paid again, and creates no expense", async () => {
    const count = async () =>
      (await get<Schemas["EntryDto"][]>(context, `/finance/books/${company.id}/entries?year=2026&per_page=100`)).length;
    const before = await count();
    await page.goto(place("/cartoes", company));
    await expect(page.getByText(/^Disponível R\$\s4\.300,00 de R\$\s5\.000,00$/)).toBeVisible();
    await page.getByRole("link", { name: "Ver faturas de Cartão Azul" }).click();
    await expect(heading(page, "Cartão Azul · Fatura de outubro de 2026", 2)).toBeVisible();
    await expect(button(page, "Anúncio antes do fechamento")).toBeVisible();
    await expect(button(page, "Anúncio depois do fechamento")).toHaveCount(0);

    const pay = async () => {
      await button(page, "Registrar pagamento").click();
      const form = dialog(page, "Registrar pagamento da fatura");
      await expect(form.getByText(/^R\$\s600,00$/)).toBeVisible();
      await form.getByLabel("Data do pagamento").fill("2026-10-12");
      await form.getByRole("button", { name: "Registrar pagamento" }).click();
      await expect(page.getByText("Paga em 12/10/2026 pela conta Conta Exemplo.")).toBeVisible();
    };
    await pay();
    await button(page, "Desfazer pagamento").click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Desfazer pagamento" }).click();
    await expect(page.getByText("Pagamento desfeito.")).toBeVisible();
    await expect(page.getByText("Atrasada", { exact: true })).toBeVisible();
    await pay();
    await page.getByRole("link", { name: "Todos os cartões" }).click();
    await expect(page.getByText(/^Disponível R\$\s4\.900,00 de R\$\s5\.000,00$/)).toBeVisible();
    expect(await count()).toBe(before);
  });

  await test.step("a late charge shows on every notice, and paying it creates the expense and moves the cycle", async () => {
    await page.goto(place("/avisos", company));
    await button(page, "Nova cobrança").first().click();
    const form = dialog(page, "Nova cobrança");
    await form.getByLabel("Cobrança", { exact: true }).fill("Internet");
    await form.getByLabel("Valor de referência em reais").fill("120,00");
    await form.getByLabel("Categoria", { exact: true }).selectOption("Ferramentas e infraestrutura");
    await button(page, "Continuar").click();
    await form.getByLabel("Dia do vencimento", { exact: true }).fill("15");
    await form.getByLabel("Dia do aviso").fill("10");
    await form.getByRole("button", { name: "Já pagou este vencimento? Informe em “Pago até”." }).click();
    await form.getByLabel("Pago até (opcional)").fill("2026-09-15");
    await expect(form.getByText(/^Próximo vencimento: 15\/10\/2026\./)).toBeVisible();
    await button(page, "Salvar").click();
    await expect(page.getByText("Cobrança salva.")).toBeVisible();
    await expect(region(page, "Atrasado (1)")).toBeVisible();

    const pay = async () => {
      await page.goto("/");
      const block = page.getByRole("region", { name: /^Cobranças a vencer/ });
      await expect(block.getByText("Internet")).toBeVisible();
      await block.getByRole("button", { name: "Registrar pagamento de Internet" }).click();
      const payment = dialog(page, "Registrar pagamento de Internet");
      await expect(payment.getByText("Vencimento de 15/10/2026")).toBeVisible();
      await expect(payment.getByLabel("Valor pago em reais")).toHaveValue("120,00");
      await payment.getByLabel("Data do pagamento").fill("2026-10-15");
      await payment.getByRole("button", { name: "Registrar pagamento" }).click();
      await expect(page.getByText(/^Pagamento registrado\./)).toBeVisible();
    };
    const recorded = async () => {
      const [charge] = await get<Schemas["ChargeDto"][]>(context, `/finance/books/${company.id}/charges`);
      const entries = await get<Schemas["EntryDto"][]>(context, `/finance/books/${company.id}/entries?year=2026&text=Internet`);
      return [charge.next_due_date, ...entries.map(({ date, amount, status }) => `${date} ${amount} ${status}`)];
    };
    const paid = ["2026-11-15", "2026-10-15 12000 settled"];
    await pay();
    expect(await recorded()).toEqual(paid);

    // Undone, nothing of it stays in the book. The totals of the next steps count it once.
    await page.goto(place("/avisos", company));
    await button(page, "Internet").click();
    await dialog(page, "Internet").getByRole("button", { name: "Desfazer último pagamento" }).click();
    const question = page.getByRole("alertdialog");
    await expect(question).toContainText(/O gasto de R\$\s120,00 será excluído e a cobrança volta ao vencimento de 15\/10\/2026\./);
    await question.getByRole("button", { name: "Desfazer pagamento" }).click();
    await expect(page.getByText("Pagamento desfeito.")).toBeVisible();
    expect(await recorded()).toEqual(["2026-10-15"]);
    await pay();
    expect(await recorded()).toEqual(paid);
  });

  await test.step("the summary of the company matches, for the month and for the year", async () => {
    await page.goto(place("", company, october));
    await expectStatement(page, "Outubro de 2026", companyOctober);
    await expectStatement(page, "Ano de 2026", companyYear);
    await expect(region(page, "Ano de 2026").getByText(/R\$\s1\.000,00/).first()).toBeVisible();
    await region(page, "Outubro de 2026").getByRole("link", { name: /^Gastos, total/ }).click();
    await expect(heading(page, "Lançamentos")).toBeVisible();
    await expect(page.getByRole("definition").filter({ hasText: /1\.303,34/ })).toBeVisible();
    await expect(page.getByRole("table").getByRole("row")).toHaveCount(6);
  });

  await test.step("the cash flow carries the balance month by month", async () => {
    await page.goto(place("/fluxo-de-caixa", company, { ano: "2026" }));
    const row = (month: string) =>
      page.getByRole("region", { name: "Fluxo de caixa de 2026" }).getByRole("row").filter({ has: page.getByRole("rowheader", { name: new RegExp(`^${month}`) }) });
    await expect(row("Setembro")).toContainText(/R\$\s1\.000,00/);
    await expect(row("Outubro")).toContainText(/6\.846,66.*7\.846,66/);
    await expect(row("Novembro")).toContainText(/333,33.*7\.513,33/);
    await expect(row("Dezembro")).toContainText(/333,33.*7\.180,00/);
  });

  await test.step("the summary of the person matches", async () => {
    await page.goto(place("", personal, october));
    await expectStatement(page, "Outubro de 2026", {
      Receitas: ["2.000,00", "2.000,00"],
      Gastos: ["-150,00", "-150,00"],
      Resultado: ["1.850,00", "1.850,00"],
      Investimentos: ["0,00", "0,00"],
      Resgates: ["0,00", "0,00"],
      Aportes: ["0,00", "0,00"],
      Retiradas: ["0,00", "0,00"],
      "Saldo do mês": ["1.850,00", "1.850,00"],
      "Saldo acumulado": ["1.850,00", "1.850,00"],
    });
  });

  await test.step("changing the transfer on one side changes both, and removing the personal money removes the three", async () => {
    await page.goto(place("/lancamentos", personal, october));
    await button(page, "Retirada para Pessoal").click();
    await button(page, "abra a transferência").click();
    const edit = dialog(page, "Editar transferência");
    await edit.getByLabel("Valor em reais").fill("2.500,00");
    await button(page, "Salvar").click();
    await expect(edit).toHaveCount(0);
    await button(page, "Placa de venda").click();
    await button(page, "abra o gasto").click();
    await button(page, /^Excluir/).click();
    await page.getByRole("alertdialog").getByRole("button", { name: /^Excluir/ }).click();
    await expect(page.getByText("Gasto e aporte excluídos.")).toBeVisible();
    await expect(button(page, "Placa de venda")).toHaveCount(0);

    await page.goto(place("", personal, october));
    await expect.poll(async () => (await statement(page, "Outubro de 2026")).Receitas?.[0]).toBe("2.500,00");
    await page.goto(place("", company, october));
    await expectStatement(page, "Outubro de 2026", {
      ...companyOctober,
      Gastos: ["-1.153,34", "-1.053,34"],
      Resultado: ["8.846,66", "8.946,66"],
      Aportes: ["0,00", "0,00"],
      Retiradas: ["-2.500,00", "-2.500,00"],
      "Saldo do mês": ["6.346,66", "6.446,66"],
      "Saldo acumulado": ["7.346,66", "7.446,66"],
    });
  });
});

test("on the phone an entry of today is saved with three fields, and a second click creates nothing more", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const book = await createBook(context, "Empresa", "business");
  const account = await send<{ id: string }>(context, "POST", `/finance/books/${book.id}/accounts`, { name: "Conta Exemplo" });
  await createEntry(context, book, { category: "Marketing", date: "2026-10-01", amount: 1, description: "Antigo" });
  await page.setViewportSize({ width: 360, height: 800 });
  const today = new Intl.DateTimeFormat("sv-SE", { timeZone: "America/Sao_Paulo" }).format(new Date());
  const form = dialog(page, "Novo lançamento");
  const save = form.getByRole("button", { name: "Salvar", exact: true });

  await page.goto(place("/lancamentos", book));
  await button(page, "Novo lançamento").first().click();
  await expect(form.getByLabel("Valor em reais")).toBeFocused();
  await page.keyboard.type("45,9");
  await form.getByLabel("Descrição").fill("Café com cliente");
  await form.getByLabel("Categoria", { exact: true }).selectOption("Marketing");
  await form.getByRole("button", { name: /Mudar/ }).click();
  await form.getByLabel("Conta ou cartão").selectOption("Conta Exemplo");
  await save.dblclick();
  await expect(form).toHaveCount(0);
  await expect(button(page, "Café com cliente")).toBeVisible();

  await button(page, "Novo lançamento").first().click();
  await expect(form.getByRole("button", { name: /^Hoje · Conta Exemplo · Efetivado/ })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
  const entries = await get<Schemas["EntryDto"][]>(context, `/finance/books/${book.id}/entries?text=Caf%C3%A9`);
  expect(entries).toHaveLength(1);
  expect(entries[0]).toMatchObject({ date: today, amount: 4_590, status: "settled", account: { id: account.id } });
});
