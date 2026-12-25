import type { Locator } from "@playwright/test";
import { businessDate } from "../components/shared/business-date";
import { openAll } from "../e2e/record-rows";
import { button, expect, get, heading, region, signUpOwner, test, type Schemas } from "./test";

test.describe.configure({ timeout: 300_000 });

const today = businessDate();
const [year, month] = today.split("-").map(Number);
const firstOfLastMonth = new Date(Date.UTC(year, month - 2, 1)).toISOString().slice(0, 10);
// As the server: what is due on a Saturday or a Sunday may be paid until the Monday.
const daysToPay = { 6: 3, 0: 2 }[new Date(Date.UTC(year, month - 1, 25)).getUTCDay()] ?? 1;
const isThisMonthLate = Number(today.slice(8)) >= 25 + daysToPay;
const nameOf = (day: string) =>
  new Intl.DateTimeFormat("pt-BR", { month: "long", year: "numeric", timeZone: "UTC" })
    .format(new Date(day))
    .replace(/^./, (first) => first.toUpperCase());

const [rosa, caio, lia] = ["Rosa Inventada", "Caio Inventado", "Lia Inventada"];
const [house, flat] = ["Casa, Centro", "Apartamento, Setor Bueno"];

// The script of the first rent, in both ways: its fifteen steps and the five that delete it, with its names and data, on a
// phone, with only the properties and the months of rent on. On any day: what is asserted is of last month.
test("the first rent, kept by the broker and paid straight to the owner, works step by step on the phone", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const user = await get<Schemas["CurrentUserDto"]>(context, "/me");
  expect([user.properties_enabled, user.rental_months_enabled, user.developments_enabled]).toEqual([true, true, false]);
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.setViewportSize({ width: 390, height: 844 });
  // A notice stops its clock while the pointer is on it, and also when it leaves the screen under a pointer at rest: here the
  // mouse stays where it clicked, and a finger does not. It goes through the notice and out, and the notice ends in its time.
  // Through one that stays, where it is: one that is on its way out may go from under the mouse, which stops the clock again.
  await page.addLocatorHandler(
    page.locator("[data-sonner-toast]").first(),
    async () => {
      const staying = page.locator("[data-sonner-toast][data-removed=false]");
      const [box] = await staying.evaluateAll((notices) => notices.map((notice) => notice.getBoundingClientRect().toJSON() as DOMRect));
      if (box) await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
      await page.mouse.move(195, 10);
    },
    { noWaitAfter: true },
  );

  const sheet = (title: string) => page.getByRole("dialog", { name: title, exact: true });
  const question = page.getByRole("alertdialog");
  const said = (message: string | RegExp) =>
    expect(page.getByText(message, { exact: true }).filter({ visible: true }).first()).toBeVisible();
  const menu = page.getByRole("navigation", { name: "Principal" });
  const goTo = (area: string) => menu.getByRole("link", { name: area }).click();
  const main = page.getByRole("main");
  const link = (name: string) => main.getByRole("link", { name, exact: true });
  const parts = page.getByRole("navigation", { name: "Partes de Imóveis" });

  const rental = region(page, "Locação");
  const monthRow = (day: string) => rental.getByRole("button", { name: new RegExp(`^${nameOf(day)}`) });
  const paid = monthRow(firstOfLastMonth);
  const lastMonth = region(page, nameOf(firstOfLastMonth));

  async function newCustomer(form: Locator, name: string, phone: string) {
    await form.getByLabel("Buscar cliente").fill(name);
    await form.getByRole("button", { name: "Cadastrar novo cliente" }).click();
    await expect(form.getByLabel("Nome", { exact: true })).toHaveValue(name);
    await form.getByLabel("WhatsApp", { exact: true }).fill(phone);
  }

  /** Registers a property for rent and chooses its owner in the way given. */
  async function register(category: string, district: string, rent: string, chooseOwner: (form: Locator) => Promise<void>) {
    await goTo("Imóveis");
    await button(page, "Cadastrar imóvel").first().click();
    const form = sheet("Cadastrar imóvel");
    const next = form.getByRole("button", { name: "Continuar" });
    await form.getByRole("radio", { name: "Locação", exact: true }).click();
    await form.getByRole("radio", { name: category, exact: true }).click();
    await next.click();
    await form.getByLabel("Estado (UF)").fill("GO");
    await form.getByLabel("Cidade").fill("goian");
    await form.getByRole("option", { name: "Goiânia", exact: true }).click();
    await form.getByLabel("Bairro").fill(district);
    await next.click();
    await form.getByLabel("Aluguel por mês").fill(rent);
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(form).toBeHidden();
    await expect(heading(page, `${category}, ${district}`)).toBeVisible();

    await button(page, "Ir para Proprietários").first().click();
    await button(page, "Adicionar proprietário").click();
    const owner = sheet("Adicionar proprietário");
    await chooseOwner(owner);
    await owner.getByRole("button", { name: "Salvar" }).click();
    await said("Proprietário adicionado.");
    await expect(owner).toBeHidden();
  }

  async function rent(tenant: string, phone: string, amount: string, receiver: string) {
    // At the top of the record, with the row of the rental still closed.
    await button(page, "Registrar locação").first().click();
    const form = sheet("Registrar locação");
    const next = form.getByRole("button", { name: "Continuar" });
    await form.getByRole("radio", { name: "Residencial", exact: true }).click();
    await form.getByLabel("Início").fill(firstOfLastMonth);
    await form.getByRole("radio", { name: "Sem prazo" }).click();
    await next.click();
    await expect(form.getByRole("checkbox", { name: rosa })).toBeChecked();
    await newCustomer(form, tenant, phone);
    await form.getByRole("button", { name: "Cadastrar e incluir" }).click();
    await expect(form.getByRole("button", { name: new RegExp(`^Tirar.*${tenant}$`) })).toBeVisible();
    await next.click();
    await expect(form.getByLabel("Aluguel por mês")).toHaveValue(amount);
    await form.getByLabel("Dia do vencimento").fill("25");
    await next.click();
    await expect(form.getByText("Você administra este aluguel?")).toBeVisible();
    await form.getByRole("radio", { name: "Sim", exact: true }).click();
    await form.getByRole("radio", { name: receiver }).click();
    await form.getByRole("radio", { name: "Em porcentagem" }).click();
    await form.getByLabel("Taxa por mês em %").fill("10");
    await form.getByRole("radio", { name: "Só o aluguel" }).click();
    await form.getByRole("button", { name: "Registrar locação" }).click();
    await said("Locação registrada.");
    await expect(form).toBeHidden();
  }

  async function startControl() {
    // It opens by itself after the rental.
    const control = sheet("Controlar o mês a mês");
    const [startYear, startMonth] = firstOfLastMonth.split("-");
    await control.getByLabel("Mês", { exact: true }).selectOption(startMonth);
    await control.getByLabel("Ano", { exact: true }).selectOption(startYear);
    await control.getByRole("radio", { name: /^O próprio mês/ }).click();
    await control.getByRole("button", { name: "Começar controle" }).click();
    await expect(control).toBeHidden();
    await expect(paid).toContainText("Em atraso");
    await expect(monthRow(today)).toContainText(isThisMonthLate ? "Em atraso" : "A vencer");
  }

  /** Records in the open month what the sheet proposes, or another amount. */
  async function record(opener: string, title: string, submit: string, proposed: string, amount = proposed) {
    await lastMonth.getByRole("button", { name: new RegExp(`^${opener}`) }).click();
    const form = sheet(title);
    const value = form.getByLabel("Valor", { exact: true });
    await expect(value).toHaveValue(proposed);
    if (amount !== proposed) await value.fill(amount);
    await form.getByRole("button", { name: submit }).click();
    await expect(form).toBeHidden();
  }

  /** Some notices wait for the person, over what is at the end of the screen. */
  async function closeNotice(text: string) {
    const notice = page.locator("[data-sonner-toast]").filter({ hasText: text });
    await notice.getByRole("button", { name: "Fechar" }).click();
    await expect(notice).toHaveCount(0);
  }

  await test.step("before: the months of rent have their own part", async () => {
    await page.goto("/");
    await goTo("Imóveis");
    await expect(parts.getByRole("link")).toHaveText(["Imóveis", "Aluguéis do mês"]);
  });

  await test.step("1. the house, with its owner", () =>
    register("Casa", "Centro", "2.500,00", (form) => newCustomer(form, rosa, "62 90000-0021")));
  await test.step("2. its rental, which passes through the account of the broker", () =>
    rent(caio, "62 90000-0022", "2.500,00", "Passa pela minha conta"));
  await test.step("3. the control from last month, which is late", startControl);

  await test.step("4. the apartment, of the same owner", () =>
    register("Apartamento", "Setor Bueno", "2.000,00", async (form) => {
      await form.getByLabel("Buscar cliente").fill("Rosa");
      await form.getByRole("button", { name: new RegExp(`^${rosa}`) }).click();
    }));
  await test.step("5. its rental, paid straight to the owner", () =>
    rent(lia, "62 90000-0023", "2.000,00", "O inquilino paga direto ao proprietário"));
  await test.step("6. the control from last month, which is late too", startControl);

  /** Opens last month of the property from the notice in Início. */
  async function openLate(title: string) {
    await goTo("Início");
    const late = region(page, /^Aluguéis em atraso/).getByRole("listitem").filter({ hasText: title });
    // The month of today may be late too.
    await expect(late).toHaveCount(isThisMonthLate ? 2 : 1);
    await late.filter({ hasText: nameOf(firstOfLastMonth) }).getByRole("link", { name: title }).click();
    await expect(heading(page, title)).toBeVisible();
    await expect(paid).toHaveAttribute("aria-expanded", "true");
  }

  await test.step("7. Início shows both, and leads to the month of the house", async () => {
    await goTo("Início");
    const late = region(page, /^Aluguéis em atraso/);
    for (const title of [house, flat]) {
      await expect(late.getByRole("listitem").filter({ hasText: title }).filter({ hasText: nameOf(firstOfLastMonth) })).toBeVisible();
    }
    await openLate(house);
  });

  await test.step("8. the rent comes in two parts", async () => {
    await record("Registrar recebimento", "Registrar recebimento", "Salvar recebimento", "2.500,00", "1.500,00");
    await expect(paid).toContainText("Faltam R$ 1.000,00");
    await expect(paid).toContainText("Em atraso");
    await record("Registrar recebimento", "Registrar recebimento", "Salvar recebimento", "1.000,00");
    await expect(paid).toContainText("Pago");
    await expect(paid).toContainText("A repassar: R$ 2.250,00");
    const made = lastMonth.getByRole("button", { name: /^De onde vêm os valores/ });
    await expect(made).toHaveAttribute("aria-expanded", "false");
    await made.click();
    const fee = lastMonth.locator("dl > div").filter({ has: page.getByText("Taxa de administração", { exact: true }) });
    await expect(fee).toContainText("R$ 250,00");
  });

  const sum = (label: string) =>
    page.locator("dl > div").filter({ has: page.getByText(label, { exact: true }) }).filter({ visible: true });
  await test.step("9. what is of the owner is passed on", async () => {
    await goTo("Imóveis");
    await parts.getByRole("link", { name: "Aluguéis do mês" }).click();
    await expect(heading(page, "Aluguéis do mês")).toBeVisible();
    // The closed line says it, and what it opens too.
    const others = button(page, /^Outros valores/);
    await expect(others).toContainText(/De proprietários com você: R\$\s2\.250,00/);
    await others.click();
    await expect(sum("De proprietários com você")).toContainText("R$ 2.250,00");
    await page.getByRole("radio", { name: /^A repassar/ }).click();
    await expect(main.getByRole("listitem").filter({ hasText: flat })).toHaveCount(0);
    await main.getByRole("listitem").filter({ hasText: house }).getByRole("link").click();
    await expect(paid).toHaveAttribute("aria-expanded", "true");
    await record("Registrar repasse", "Registrar repasse", "Salvar repasse", "2.250,00");
    await closeNotice("A taxa do mês, R$ 250,00, ficou com você e não vai sozinha para o Financeiro");
    await expect(paid).not.toContainText("A repassar");
  });

  const finance = page.getByRole("navigation", { name: "Financeiro", exact: true });
  async function openFinance() {
    await menu.getByRole("button", { name: "Mais" }).click();
    await sheet("Mais opções").getByRole("link", { name: "Financeiro" }).click();
    await expect(page).toHaveURL(/\/financeiro(\?|$)/);
  }
  async function openEntries() {
    await openFinance();
    await finance.getByRole("link", { name: "Lançamentos" }).click();
    await expect(heading(page, "Lançamentos")).toBeVisible();
  }
  async function enter(description: string, amount: string) {
    await button(page, "Novo lançamento").first().click();
    const form = sheet("Novo lançamento");
    await form.getByRole("radio", { name: "Receita", exact: true }).click();
    await form.getByLabel("Valor em reais").fill(amount);
    await form.getByLabel("Descrição").fill(description);
    await form.getByLabel("Categoria", { exact: true }).selectOption({ label: "Outras receitas" });
    await form.getByRole("button", { name: "Salvar", exact: true }).click();
    await said("Lançamento salvo.");
    await expect(form).toBeHidden();
    await expect(button(page, description)).toBeVisible();
  }

  await test.step("10. the first book, and only the fee of the house in it", async () => {
    await openFinance();
    // Before the first book there is no way to the entries.
    await said("Comece criando um livro");
    await expect(finance).toHaveCount(0);
    await link("Criar livro").click();
    const form = sheet("Criar livro");
    await form.getByRole("radio", { name: /^Empresa \(PJ\)/ }).click();
    await form.getByRole("button", { name: "Criar livro" }).click();
    await said("Livro criado.");
    await expect(page).toHaveURL(/\/financeiro\?livro=/);
    await finance.getByRole("link", { name: "Lançamentos" }).click();
    await expect(heading(page, "Lançamentos")).toBeVisible();
    // Nothing of the rent came here by itself.
    await expect(main.getByText(/^Nenhum lançamento em /)).toBeVisible();
    await enter("Taxa da casa", "250,00");
  });

  await test.step("11. the owner of the apartment was paid", async () => {
    await openLate(flat);
    await expect(lastMonth.getByText("Confirme com o proprietário se o aluguel foi pago.")).toBeVisible();
    await record("Registrar pagamento", "Registrar pagamento ao proprietário", "Salvar pagamento", "2.000,00");
    await expect(paid).toContainText("Pago");
    await expect(paid).toContainText("Taxa a receber: R$ 200,00");
    await expect(lastMonth.getByRole("button", { name: /^Registrar repasse/ })).toHaveCount(0);
  });

  await test.step("12. the owner pays the fee", async () => {
    await record("Registrar taxa", "Registrar taxa recebida", "Salvar taxa", "200,00");
    await closeNotice("Ela não vai sozinha para o Financeiro.");
    await expect(paid).not.toContainText("Taxa a receber");
  });

  await test.step("13 and 14. the finances have the two fees, and nothing else of the rents", async () => {
    await openEntries();
    await enter("Taxa do apartamento", "200,00");
    const entries = main.getByRole("listitem").filter({ hasText: "Outras receitas" });
    await expect(entries).toHaveCount(2);
    await expect(entries.filter({ hasText: "Taxa da casa" })).toContainText("250,00");
    await expect(entries.filter({ hasText: "Taxa do apartamento" })).toContainText("200,00");
    await expect(sum("Receitas")).toContainText("450,00");
  });

  await test.step("15. both are paid, and nothing more is asked of last month", async () => {
    await goTo("Imóveis");
    await parts.getByRole("link", { name: "Aluguéis do mês" }).click();
    await button(page, "Mês anterior").click();
    await expect(page.getByText(new RegExp(`^Vencem em ${nameOf(firstOfLastMonth)}$`, "i"))).toBeVisible();
    for (const title of [house, flat]) {
      const line = main.getByRole("listitem").filter({ hasText: title });
      await expect(line).toContainText("Pago");
      await expect(line).not.toContainText(/A repassar|Taxa a receber/);
    }
    await page.getByRole("radio", { name: /^A repassar/ }).click();
    await said("Nada para repassar agora.");
    await page.getByRole("radio", { name: /^Taxa a receber/ }).click();
    await said("Nenhuma taxa a receber agora.");
  });

  /** Opens a property from the list with what is rented too, and all of its rows. */
  async function openProperty(title: string) {
    await goTo("Imóveis");
    await button(page, "Ver todos").click();
    await link(title).click();
    await expect(heading(page, title)).toBeVisible();
    await openAll(page);
  }
  async function confirm(label: string) {
    await question.getByRole("button", { name: label, exact: true }).click();
    await expect(question).toBeHidden();
  }

  await test.step("the end, 1: the records of the month", async () => {
    for (const [title, ...records] of [
      [house, "este repasse, R$ 2.250,00", "este recebimento, R$ 1.000,00", "este recebimento, R$ 1.500,00"],
      [flat, "esta taxa, R$ 200,00", "este pagamento, R$ 2.000,00"],
    ]) {
      await openProperty(title);
      if ((await paid.getAttribute("aria-expanded")) === "false") await paid.click();
      for (const one of records) {
        const remove = lastMonth.getByRole("button", { name: `Remover ${one}` });
        await remove.click();
        await confirm("Remover");
        await expect(remove).toHaveCount(0);
      }
    }
  });

  await test.step("the end, 2: the rentals", async () => {
    for (const title of [house, flat]) {
      await openProperty(title);
      await rental.getByRole("button", { name: /^Mais ações da locação/ }).click();
      await rental.getByRole("button", { name: /^Excluir registro/ }).click();
      await confirm("Excluir registro");
      await expect(rental.getByRole("button", { name: "Registrar locação" })).toBeVisible();
    }
  });

  await test.step("the end, 3: the properties", async () => {
    for (const title of [house, flat]) {
      await openProperty(title);
      const letGo = button(page, new RegExp(`^Tirar deste imóvel.*${rosa}$`));
      await letGo.click();
      await confirm("Tirar");
      await expect(letGo).toHaveCount(0);
      await button(page, "Remover imóvel").click();
      await question.getByRole("button", { name: "Remover imóvel" }).click();
      await expect(page).toHaveURL(/\/imoveis(\?|$)/);
      await expect(link(title)).toHaveCount(0);
    }
  });

  await test.step("the end, 4: the entries", async () => {
    await openEntries();
    for (const description of ["Taxa da casa", "Taxa do apartamento"]) {
      const entry = button(page, description);
      await entry.click();
      const form = sheet("Editar lançamento");
      await form.getByRole("button", { name: "Excluir", exact: true }).click();
      await confirm("Excluir lançamento");
      // Behind the sheet the list would count as gone.
      await expect(form).toBeHidden();
      await expect(entry).toHaveCount(0);
    }
  });

  await test.step("the end, 5: the three people", async () => {
    for (const name of [rosa, caio, lia]) {
      await goTo("Clientes");
      await link(name).click();
      await expect(heading(page, name)).toBeVisible();
      await button(page, "Remover cliente").click();
      await question.getByRole("button", { name: "Remover", exact: true }).click();
      await expect(page).toHaveURL(/\/clientes$/);
      await expect(link(name)).toHaveCount(0);
    }
  });
});
