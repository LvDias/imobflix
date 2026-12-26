import { readFileSync } from "node:fs";
import type { Locator } from "@playwright/test";
import { businessDate, formatDay } from "../components/shared/business-date";
import { choose, photosOf } from "./files";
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

const [olga, tomas, carla] = ["Olga Inventada", "Tomás Inventado", "Carla Inventada"];
const house = "Casa, Centro";
const launch = "Residencial Exemplo do Parque";
// The file that goes with the script, byte by byte: every row of it is invented.
const spreadsheet = {
  name: "ver-tudo-tabela.xlsx",
  mimeType: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
  buffer: readFileSync("e2e-stack/ver-tudo-tabela.xlsx"),
};

// The script that shows properties, rents and developments to a person: the same order and data, each part on the device
// that it asks for.
test("the script to see everything works step by step, on the computer and on the phone, and leaves nothing in the lists", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  await page.emulateMedia({ reducedMotion: "reduce" });
  const [photo] = await photosOf(context, "teal");

  const sheet = (title: string) => page.getByRole("dialog", { name: title, exact: true });
  const question = page.getByRole("alertdialog");
  const said = (message: string | RegExp) =>
    expect(page.getByText(message, { exact: true }).filter({ visible: true }).first()).toBeVisible();
  const menu = page.getByRole("navigation", { name: "Principal" });
  const goTo = (area: string) => menu.getByRole("link", { name: area }).click();
  /** The other device opens the site anew, and has a menu of its own. */
  async function take(device: "computer" | "phone") {
    const isWide = device === "computer";
    await page.setViewportSize({ width: isWide ? 1280 : 360, height: 800 });
    await page.goto("/");
    await expect(menu.getByRole("link", { name: "Configurações" })).toHaveCount(isWide ? 1 : 0);
    await expect(menu.getByRole("button", { name: "Mais" })).toHaveCount(isWide ? 0 : 1);
    await expect(menu.getByRole("link", { name: "Imóveis" })).toBeVisible();
  }
  /** On the computer a list is a table, and not cards. */
  const rowOf = (table: string | RegExp, name: string) =>
    page.getByRole("table", { name: table, exact: true }).getByRole("row").filter({ has: page.getByRole("link", { name, exact: true }) });
  const parts = page.getByRole("navigation", { name: "Partes de Imóveis" });
  const link = (name: string) => page.getByRole("link", { name, exact: true });

  /** Types who is not in Clientes yet, as the script says, up to the WhatsApp. */
  async function newCustomer(form: Locator, name: string, phone: string) {
    await form.getByLabel("Buscar cliente").fill(name);
    await form.getByRole("button", { name: "Cadastrar novo cliente" }).click();
    await expect(form.getByLabel("Nome", { exact: true })).toHaveValue(name);
    await form.getByLabel("WhatsApp", { exact: true }).fill(phone);
  }

  const rental = region(page, "Locação");
  const monthRow = (day: string) => rental.getByRole("button", { name: new RegExp(`^${nameOf(day)}`) });
  const lastMonth = region(page, nameOf(firstOfLastMonth));
  const area = region(page, "Imóvel e valores");
  const plans = region(page, "Plantas e preços");
  const plan = (name: string) => plans.getByRole("listitem").filter({ has: page.getByRole("heading", { name, exact: true, level: 3 }) });

  await test.step("before: the three parts are there", async () => {
    await take("computer");
    await goTo("Imóveis");
    await expect(parts.getByRole("link")).toHaveText(["Imóveis", "Aluguéis do mês", "Empreendimentos"]);
  });

  await test.step("1. a house for rent, with its owner", async () => {
    const ownerFirst = page.getByText("Para registrar uma locação, adicione antes um proprietário ao imóvel.");
    await button(page, "Cadastrar imóvel").first().click();
    const form = sheet("Cadastrar imóvel");
    await form.getByRole("radio", { name: "Locação", exact: true }).click();
    await form.getByRole("radio", { name: "Casa", exact: true }).click();
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByLabel("Estado (UF)").fill("GO");
    await form.getByLabel("Cidade").fill("Goiânia");
    await form.getByLabel("Bairro").fill("Centro");
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByLabel("Aluguel por mês").fill("2.500,00");
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(heading(page, house)).toBeVisible();
    await expect(page.getByText("IM-0001", { exact: true }).filter({ visible: true }).first()).toBeVisible();
    await expect(ownerFirst).toHaveCount(1);
    await openAll(page);

    await button(page, "Ir para Proprietários").first().click();
    await button(page, "Adicionar proprietário").click();
    const owner = sheet("Adicionar proprietário");
    await newCustomer(owner, olga, "62 90000-0001");
    await owner.getByRole("button", { name: "Salvar" }).click();
    await said("Proprietário adicionado.");
    await expect(owner).toBeHidden();
    await expect(ownerFirst).toHaveCount(0);
  });

  await test.step("1. the authorization to advertise it", async () => {
    const section = region(page, "Autorização para anunciar");
    await section.getByRole("button", { name: "Registrar autorização" }).click();
    const form = sheet("Registrar autorização");
    await expect(form.getByRole("checkbox", { name: olga })).toBeChecked();
    await form.getByLabel("A quem foi dada").fill("Corretor Exemplo");
    await expect(form.getByRole("radio", { name: "Locação", exact: true })).toBeChecked();
    await form.getByLabel("Início").fill(firstOfLastMonth);
    await form.getByRole("radio", { name: "Prazo indeterminado" }).click();
    await form.getByRole("radio", { name: "Não", exact: true }).click();
    await form.getByRole("button", { name: "Salvar" }).click();
    await said("Autorização registrada.");
    await expect(form).toBeHidden();
    await expect(section.getByText("Em vigor", { exact: true })).toBeVisible();
    await expect(section.getByText("Falta o arquivo assinado.")).toBeVisible();
  });

  await test.step("1. the owner is in Clientes too", async () => {
    await goTo("Clientes");
    await expect(rowOf(/^Clientes, página 1/, olga)).toContainText("90000-0001");
    await goTo("Imóveis");
    await expect(page.getByRole("table", { name: "Imóveis", exact: true }).getByRole("columnheader")).toHaveText([
      "Imóvel",
      "Bairro",
      "Preço",
      "Características",
      "Situação",
    ]);
    for (const text of ["IM-0001", "Centro", "R$ 2.500,00", "Disponível"]) {
      await expect(rowOf("Imóveis", house)).toContainText(text);
    }
    await rowOf("Imóveis", house).getByRole("link").click();
    await expect(heading(page, house)).toBeVisible();
    await openAll(page);
  });

  await test.step("2. the rental of the house", async () => {
    await rental.getByRole("button", { name: "Registrar locação" }).click();
    const form = sheet("Registrar locação");
    await form.getByRole("radio", { name: "Residencial", exact: true }).click();
    await form.getByLabel("Início").fill(firstOfLastMonth);
    await form.getByRole("radio", { name: "Sem prazo" }).click();
    await form.getByRole("button", { name: "Continuar" }).click();
    await expect(form.getByRole("checkbox", { name: olga })).toBeChecked();
    await newCustomer(form, tomas, "62 90000-0002");
    await form.getByRole("button", { name: "Cadastrar e incluir" }).click();
    await expect(form.getByRole("button", { name: new RegExp(`^Tirar.*${tomas}$`) })).toBeVisible();
    await form.getByRole("button", { name: "Continuar" }).click();
    await expect(form.getByLabel("Aluguel por mês")).toHaveValue("2.500,00");
    await form.getByLabel("Dia do vencimento").fill("25");
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByRole("radio", { name: "Sim", exact: true }).click();
    await form.getByRole("radio", { name: "Passa pela minha conta" }).click();
    await form.getByRole("radio", { name: "Em porcentagem" }).click();
    await form.getByLabel("Taxa por mês em %").fill("10");
    await form.getByRole("radio", { name: "Só o aluguel" }).click();
    await form.getByRole("button", { name: "Registrar locação" }).click();
    await said("Locação registrada.");
    await expect(form).toBeHidden();
    await said("Alugado");
  });

  await test.step("2. the control starts last month, which is late", async () => {
    // It opens by itself after the rental.
    const control = sheet("Controlar o mês a mês");
    const [startYear, startMonth] = firstOfLastMonth.split("-");
    await control.getByLabel("Mês", { exact: true }).selectOption(startMonth);
    await control.getByLabel("Ano", { exact: true }).selectOption(startYear);
    await control.getByRole("radio", { name: /^De fevereiro/ }).click();
    await control.getByRole("button", { name: "Começar controle" }).click();
    await expect(control).toBeHidden();
    await expect(monthRow(firstOfLastMonth)).toContainText("Em atraso");
    await expect(monthRow(today)).toContainText(isThisMonthLate ? "Em atraso" : "A vencer");
  });

  const paid = monthRow(firstOfLastMonth);
  async function receive(proposed: string, amount = proposed) {
    await lastMonth.getByRole("button", { name: /^Registrar recebimento/ }).click();
    const form = sheet("Registrar recebimento");
    const value = form.getByLabel("Valor", { exact: true });
    await expect(value).toHaveValue(proposed);
    await value.fill(amount);
    await form.getByRole("button", { name: "Salvar recebimento" }).click();
    await expect(form).toBeHidden();
  }

  await test.step("3. from Início to the late month, received in two parts", async () => {
    await take("phone");
    // The month of today may be late too, with the same house.
    const late = region(page, /^Aluguéis em atraso/).getByRole("listitem").filter({ hasText: house });
    await expect(late).toHaveCount(isThisMonthLate ? 2 : 1);
    await late.filter({ hasText: nameOf(firstOfLastMonth) }).getByRole("link", { name: house }).click();
    await expect(paid).toBeFocused();
    await expect(paid).toHaveAttribute("aria-expanded", "true");
    await receive("2.500,00", "1.500,00");
    await expect(paid).toContainText("Faltam R$ 1.000,00");
    await receive("1.000,00");
    await expect(paid).toContainText("Pago");
    await expect(paid).toContainText("A repassar: R$ 2.250,00");
  });

  await test.step("3. what is of the owner is seen in the month, and passed on", async () => {
    await goTo("Imóveis");
    await parts.getByRole("link", { name: "Aluguéis do mês" }).click();
    await expect(heading(page, "Aluguéis do mês")).toBeVisible();
    const ofOwners = page.locator("dl > div").filter({ has: page.getByText("De proprietários com você", { exact: true }) });
    const others = page.getByRole("button", { name: /^Dinheiro dos proprietários/ });
    await expect(others).toContainText(/De proprietários com você: R\$\s2\.250,00/);
    await others.click();
    await expect(ofOwners).toContainText("R$ 2.250,00");
    await page.getByRole("radio", { name: /^A repassar/ }).click();
    await page.getByRole("main").getByRole("listitem").filter({ hasText: house }).getByRole("link").click();
    await expect(paid).toBeFocused();
    await lastMonth.getByRole("button", { name: /^Registrar repasse/ }).click();
    const form = sheet("Registrar repasse");
    await expect(form.getByLabel("Valor", { exact: true })).toHaveValue("2.250,00");
    await form.getByRole("button", { name: "Salvar repasse" }).click();
    await said("Repasse registrado.");
    await expect(form).toBeHidden();
    const notice = page.locator("[data-sonner-toast]").filter({ hasText: "A taxa do mês, R$ 250,00, ficou com você" });
    await notice.getByRole("button", { name: "Fechar" }).click();
    await expect(notice).toHaveCount(0);
    await expect(paid).not.toContainText("A repassar");
  });

  await test.step("3. a photo, which is the cover", async () => {
    await button(page, "Pôr fotos").click();
    await expect(button(page, "Adicionar fotos")).toBeFocused();
    const photos = region(page, "Fotos");
    await choose(page, photos.getByRole("button", { name: "Adicionar fotos" }), photo);
    const image = photos.getByRole("img", { name: "Foto 1" });
    await expect(image).toBeVisible({ timeout: 60_000 });
    await image.scrollIntoViewIfNeeded();
    await expect.poll(() => image.evaluate((element: HTMLImageElement) => element.naturalWidth)).toBeGreaterThan(0);
    await expect(photos.getByText("Capa", { exact: true })).toBeVisible();
  });

  await test.step("4. a development with two floor plans", async () => {
    await take("computer");
    await goTo("Imóveis");
    await parts.getByRole("link", { name: "Empreendimentos" }).click();
    await button(page, "Cadastrar empreendimento").first().click();
    const form = sheet("Cadastrar empreendimento");
    await form.getByLabel("Nome do empreendimento").fill(launch);
    await form.getByLabel("Construtora").fill("Construtora Exemplo");
    await form.getByLabel("Categoria principal").selectOption("Apartamento");
    await form.getByLabel("Estado (UF)").fill("GO");
    await form.getByLabel("Cidade").fill("Goiânia");
    await form.getByLabel("Bairro").fill("Setor Bueno");
    await form.getByRole("button", { name: "Salvar" }).click();
    await said("Empreendimento cadastrado.");
    await expect(heading(page, launch)).toBeVisible();
    for (const name of ["2 quartos", "3 quartos"]) {
      await button(page, "Adicionar planta").click();
      const added = sheet("Adicionar planta");
      await added.getByLabel("Nome da planta").fill(name);
      await added.getByLabel("Categoria").selectOption("Apartamento");
      await added.getByRole("radio", { name: "Disponível", exact: true }).click();
      await added.getByRole("button", { name: "Salvar" }).click();
      await expect(added).toBeHidden();
      await expect(heading(page, name, 3)).toBeVisible();
    }
  });

  const priceOf = (form: Locator, name: string) =>
    form.getByRole("group", { name: new RegExp(`^${name}`) }).getByRole("textbox", { name: "Preço", exact: true });

  await test.step("4. the first price list, and a deal from the floor plan", async () => {
    await button(page, "Nova tabela").click();
    const list = sheet("Nova tabela");
    await list.getByLabel("Vale a partir de").fill(firstOfLastMonth);
    await priceOf(list, "2 quartos").fill("400.000,00");
    await priceOf(list, "3 quartos").fill("580.000,00");
    await list.getByRole("button", { name: "Salvar tabela" }).click();
    await said(`Tabela salva. Vale desde ${formatDay(firstOfLastMonth)}.`);
    await expect(list).toBeHidden();
    await expect(plan("2 quartos")).toContainText("R$ 400.000,00");
    await expect(plan("3 quartos")).toContainText("R$ 580.000,00");

    await plans.getByRole("button", { name: "Criar negócio 2 quartos" }).click();
    const deal = sheet("Novo negócio");
    await newCustomer(deal, carla, "62 90000-0003");
    await deal.getByRole("radio", { name: "Comprar" }).click();
    await expect(deal.getByLabel("Valor em reais (opcional)")).toHaveValue("400.000,00");
    await deal.getByRole("button", { name: "Salvar" }).click();
    await expect(page).toHaveURL(/\/negocios\/[0-9a-f-]{36}$/);
    await expect(area).toContainText("R$ 400.000,00");
  });

  await test.step("5. the new prices come from the spreadsheet, checked before they are saved", async () => {
    await area.getByRole("link", { name: launch }).click();
    await expect(heading(page, launch)).toBeVisible();
    const id = new URL(page.url()).pathname.split("/").at(-1);
    const countLists = async () => (await get<Schemas["PriceListDto"][]>(context, `/developments/${id}/price-lists`)).length;
    await button(page, "Importar planilha").click();
    const form = sheet("Importar planilha");
    const next = () => form.getByRole("button", { name: "Continuar" }).click();
    await choose(page, form.getByRole("button", { name: "Escolher arquivo" }), spreadsheet);

    await form.getByLabel("Linha dos títulos").selectOption({ label: "Linha 2: Unidade, Tipo, Preço, Entrada, Parcela" });
    await form.getByLabel("Planta", { exact: true }).selectOption({ label: "Coluna B: Tipo" });
    await form.getByLabel("Preço", { exact: true }).selectOption({ label: "Coluna C: Preço" });
    await form.getByLabel("Entrada (opcional)").selectOption({ label: "Coluna D: Entrada" });
    await form.getByLabel("Parcela por mês (opcional)").selectOption({ label: "Coluna E: Parcela" });
    await next();
    for (const name of ["2 quartos", "3 quartos"]) {
      await expect(form.getByLabel(name, { exact: true }).locator("option:checked")).toHaveText(name);
    }
    await form.getByLabel("Cobertura", { exact: true }).selectOption({ label: "Não usar" });
    await next();
    await form.getByRole("radio", { name: "O menor: R$ 595.000,00" }).click();
    await next();

    await expect(form.getByRole("heading", { name: "Confira antes de salvar" })).toBeVisible();
    await expect(priceOf(form, "2 quartos")).toHaveValue("420.000,00");
    await expect(priceOf(form, "3 quartos")).toHaveValue("595.000,00");
    expect(await countLists()).toBe(1);
    await form.getByLabel("Vale a partir de").fill(today);
    await form.getByRole("button", { name: "Salvar tabela" }).click();
    await said(`Tabela salva. Vale desde ${formatDay(today)}.`);
    await expect(form).toBeHidden();
    await expect(plan("2 quartos")).toContainText("R$ 420.000,00");
    await expect(plan("3 quartos")).toContainText("R$ 595.000,00");
    expect(await countLists()).toBe(2);
  });

  await test.step("5. the deal keeps its value, and says the price of today", async () => {
    await region(page, "Negócios").getByRole("link", { name: carla }).click();
    await expect(area).toContainText("Na tabela atual: R$ 420.000,00.");
    await expect(area).toContainText("R$ 400.000,00");
  });

  await test.step("the end: the records of the month, the rental and the house", async () => {
    await goTo("Imóveis");
    // The list starts with what is on the market, and the house is rented.
    await said("Nenhum imóvel no mercado");
    await button(page, "Ver todos").click();
    // Beside the search only on the computer: on the phone it is inside Filtros.
    await expect(page.getByLabel("Situação", { exact: true }).filter({ visible: true }).locator("option:checked")).toHaveText("Todas");
    await expect(rowOf("Imóveis", house)).toContainText("Alugado");
    await rowOf("Imóveis", house).getByRole("link").click();
    await expect(heading(page, house)).toBeVisible();
    await openAll(page);
    if ((await paid.getAttribute("aria-expanded")) === "false") await paid.click();
    for (const record of ["este repasse, R$ 2.250,00", "este recebimento, R$ 1.000,00", "este recebimento, R$ 1.500,00"]) {
      const remove = lastMonth.getByRole("button", { name: `Remover ${record}` });
      await remove.click();
      await question.getByRole("button", { name: "Remover", exact: true }).click();
      await expect(question).toBeHidden();
      await expect(remove).toHaveCount(0);
    }
    await rental.getByRole("button", { name: /^Mais ações da locação/ }).click();
    await rental.getByRole("button", { name: /^Excluir registro/ }).click();
    await question.getByRole("button", { name: "Excluir registro" }).click();
    await said("Registro da locação excluído.");
    await expect(question).toBeHidden();

    await button(page, new RegExp(`^Tirar deste imóvel.*${olga}$`)).click();
    await question.getByRole("button", { name: "Tirar", exact: true }).click();
    await said("Proprietário removido do imóvel.");
    await button(page, "Remover imóvel").click();
    await question.getByRole("button", { name: "Remover imóvel" }).click();
    await said("Imóvel removido.");
    await expect(page).toHaveURL(/\/imoveis(\?|$)/);
  });

  await test.step("the end: the deal, the development and the three people", async () => {
    await goTo("Negócios");
    await link(carla).click();
    await button(page, "Remover negócio").click();
    await question.getByRole("button", { name: "Remover negócio" }).click();
    await said("Negócio removido.");
    await expect(page).toHaveURL(/\/negocios(\?|$)/);
    await expect(link(carla)).toHaveCount(0);

    await goTo("Imóveis");
    await parts.getByRole("link", { name: "Empreendimentos" }).click();
    await link(launch).click();
    await button(page, "Remover empreendimento").click();
    await question.getByRole("button", { name: "Remover empreendimento" }).click();
    await said("Empreendimento removido.");

    for (const name of [olga, tomas, carla]) {
      await goTo("Clientes");
      await rowOf(/^Clientes, página 1/, name).getByRole("link", { name, exact: true }).click();
      await expect(heading(page, name)).toBeVisible();
      await button(page, "Remover cliente").click();
      await question.getByRole("button", { name: "Remover", exact: true }).click();
      await expect(page).toHaveURL(/\/clientes$/);
      await expect(link(name)).toHaveCount(0);
    }
  });

  await test.step("the end: everything waits in the lists of what was removed", async () => {
    const kept = (text: string) => expect(page.getByText(text).filter({ visible: true }).first()).toBeVisible();
    await link("Clientes removidos").click();
    await expect(heading(page, "Clientes removidos")).toBeVisible();
    for (const name of [olga, tomas, carla]) {
      await expect(page.getByRole("table", { name: "Clientes removidos" }).getByRole("row").filter({ hasText: name })).toBeVisible();
    }
    await goTo("Imóveis");
    await link("Imóveis removidos").click();
    await expect(heading(page, "Imóveis removidos")).toBeVisible();
    await kept(house);
    await goTo("Imóveis");
    await parts.getByRole("link", { name: "Empreendimentos" }).click();
    await link("Empreendimentos removidos").click();
    await expect(heading(page, "Empreendimentos removidos")).toBeVisible();
    await kept(launch);
  });
});
