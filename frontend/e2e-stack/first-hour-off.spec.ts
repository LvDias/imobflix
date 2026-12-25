import type { Locator } from "@playwright/test";
import { businessDate } from "../components/shared/business-date";
import { openAll } from "../e2e/record-rows";
import { choose, photosOf } from "./files";
import { button, expect, get, heading, newPhone, region, send, signUpOwner, test, type Schemas } from "./test";

test.describe.configure({ timeout: 300_000 });

const today = businessDate();
const [flat, house] = ["Apartamento de 2 quartos, Setor Bueno", "Casa, Centro"];
const [marta, bruno, davi] = ["Marta Inventada", "Bruno Inventado", "Davi Inventado"];

// The script of the first hour with properties on: its twelve steps, names and data, on a phone, with only that key on.
test("the first hour with only the properties on works step by step on the phone", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const user = await get<Schemas["CurrentUserDto"]>(context, "/me");
  expect([user.properties_enabled, user.developments_enabled, user.rental_months_enabled]).toEqual([true, false, false]);
  await page.emulateMedia({ reducedMotion: "reduce" });
  const [photo] = await photosOf(context, "teal");

  const sheet = (title: string) => page.getByRole("dialog", { name: title, exact: true });
  const question = page.getByRole("alertdialog");
  const said = (message: string | RegExp) =>
    expect(page.getByText(message, { exact: true }).filter({ visible: true }).first()).toBeVisible();
  const menu = page.getByRole("navigation", { name: "Principal" });
  const goTo = (area: string) => menu.getByRole("link", { name: area }).click();
  const link = (name: string) => page.getByRole("main").getByRole("link", { name, exact: true });

  async function newCustomer(form: Locator, name: string, phone: string) {
    await form.getByLabel("Buscar cliente").fill(name);
    await form.getByRole("button", { name: "Cadastrar novo cliente" }).click();
    await expect(form.getByLabel("Nome", { exact: true })).toHaveValue(name);
    await form.getByLabel("WhatsApp", { exact: true }).fill(phone);
  }

  /** The steps of the registration, up to the price. */
  async function register(purpose: string, category: string, district: string, price: string, amount: string, more?: (form: Locator) => Promise<void>) {
    await button(page, "Cadastrar imóvel").first().click();
    const form = sheet("Cadastrar imóvel");
    const next = form.getByRole("button", { name: "Continuar" });
    await expect(form.getByRole("heading", { name: "O imóvel", exact: true })).toBeVisible();
    await form.getByRole("radio", { name: purpose, exact: true }).click();
    await form.getByRole("radio", { name: category, exact: true }).click();
    await next.click();
    await expect(form.getByRole("heading", { name: "Onde fica" })).toBeVisible();
    await form.getByLabel("Estado (UF)").fill("GO");
    // The city comes from the list, by a part of its name and without the accent.
    await form.getByLabel("Cidade").fill("goian");
    await form.getByRole("option", { name: "Goiânia", exact: true }).click();
    await expect(form.getByLabel("Cidade")).toHaveValue("Goiânia");
    await form.getByLabel("Bairro").fill(district);
    await next.click();
    await expect(form.getByRole("heading", { name: "Preço (opcional)" })).toBeVisible();
    await form.getByLabel(price).fill(amount);
    await more?.(form);
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(form).toBeHidden();
  }

  await test.step("1. on the computer Imóveis comes right after Financeiro", async () => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto("/");
    await expect(menu.getByRole("link", { name: "Imóveis" })).toBeVisible();
    const names = await menu.getByRole("link").allInnerTexts();
    const position = (name: string) => names.findIndex((text) => text.trim().startsWith(name));
    expect(position("Imóveis")).toBe(position("Financeiro") + 1);
  });

  const more = sheet("Mais opções");
  await test.step("1. on the phone it takes the place of Financeiro, which goes to Mais", async () => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto("/");
    await expect(menu.getByRole("link")).toHaveText(["Início", "Clientes", "Negócios", "Imóveis"]);
    await menu.getByRole("button", { name: "Mais" }).click();
    await expect(more.getByRole("link", { name: "Financeiro" })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(more).toBeHidden();
  });

  const nextSteps = region(page, "Próximos passos");
  await test.step("2. Início offers the first property, before and after the first customer", async () => {
    const first = region(page, "Comece pelo primeiro cliente");
    await expect(first.getByRole("link", { name: "Cadastrar imóvel" })).toBeVisible();
    await expect(first.getByRole("link", { name: "Cadastrar empreendimento" })).toHaveCount(0);
    await expect(nextSteps).toHaveCount(0);
    await send(context, "POST", "/contacts", { name: "Rui Inventado", whatsapp: newPhone() });
    await page.reload();
    await expect(nextSteps.getByRole("link", { name: "Cadastrar imóvel" })).toBeVisible();
    await expect(nextSteps.getByRole("link", { name: "Cadastrar empreendimento" })).toHaveCount(0);
    await expect(page.getByRole("main").getByRole("heading", { level: 2 }).last()).toHaveText("Próximos passos");
  });

  await test.step("3. Imóveis is empty, and has no other part", async () => {
    await goTo("Imóveis");
    await said("Nenhum imóvel ainda");
    await said(/^Cadastre os imóveis que você vende ou aluga\./);
    await expect(page.getByRole("searchbox")).toBeVisible();
    await expect(button(page, "Filtros")).toBeVisible();
    await expect(page.getByRole("link", { name: /^(Aluguéis do mês|Empreendimentos)/ })).toHaveCount(0);
  });

  await test.step("4. the apartment for sale", async () => {
    await register("Venda", "Apartamento", "Setor Bueno", "Preço de venda", "450.000,00", async (form) => {
      await form.getByRole("button", { name: "Continuar" }).click();
      await form.getByLabel(/^Área privativa/).fill("68");
      const oneMore = form.getByRole("button", { name: "Um quarto a mais" });
      await oneMore.click();
      await oneMore.click();
      await expect(form.getByLabel("Quartos", { exact: true })).toHaveValue("2");
    });
    await expect(heading(page, flat)).toBeVisible();
    await said("IM-0001");
  });

  await test.step("5. what is missing leads to its place, and the rest is in closed rows", async () => {
    await button(page, "Faltam 4 dados").click();
    const missing = region(page, "Falta preencher");
    await expect(missing.getByRole("listitem")).toHaveText(["Fotos", "CEP e número", "Proprietário", "Descrição"]);
    await said("Nada disso impede usar o imóvel.");
    await expect(button(page, "Abrir tudo")).toBeVisible();
    await expect(button(page, "Adicionar proprietário")).toHaveCount(0);
    await missing.getByRole("button", { name: "Proprietário", exact: true }).click();
    await expect(button(page, "Adicionar proprietário")).toBeFocused();
  });

  await test.step("6. the owner enters Clientes too, without a deal", async () => {
    await button(page, "Adicionar proprietário").click();
    const form = sheet("Adicionar proprietário");
    await newCustomer(form, marta, "62 90000-0011");
    await form.getByRole("button", { name: "Salvar" }).click();
    await said("Proprietário adicionado.");
    await expect(form).toBeHidden();
    await expect(button(page, "Faltam 3 dados")).toBeVisible();
    const people = await get<Schemas["ContactDto"][]>(context, "/contacts");
    expect(people.map(({ name }) => name)).toContain(marta);
    expect(await get(context, "/deals")).toEqual([]);
  });

  await test.step("7. the authorization, which advertises nothing", async () => {
    const section = region(page, "Autorização para anunciar");
    await section.getByRole("button", { expanded: false }).click();
    await section.getByRole("button", { name: "Registrar autorização" }).click();
    const form = sheet("Registrar autorização");
    await expect(form.getByRole("checkbox", { name: marta })).toBeChecked();
    await form.getByLabel("A quem foi dada").fill("Corretor Exemplo");
    await form.getByLabel("Início").fill(today);
    await form.getByRole("radio", { name: "Prazo indeterminado" }).click();
    await form.getByRole("radiogroup", { name: "Exclusiva" }).getByRole("radio", { name: "Não", exact: true }).click();
    await form.getByRole("button", { name: "Salvar" }).click();
    await said("Autorização registrada.");
    await expect(form).toBeHidden();
    await expect(section.getByText("Em vigor", { exact: true })).toBeVisible();

    await menu.getByRole("button", { name: "Mais" }).click();
    await more.getByRole("link", { name: "Publicações" }).click();
    await said("Disponível em breve");
    await goTo("Imóveis");
    await link(flat).click();
    await expect(heading(page, flat)).toBeVisible();
  });

  await test.step("8. a photo, after one in HEIC that is refused", async () => {
    await button(page, "Pôr fotos").click();
    const photos = region(page, "Fotos");
    const add = photos.getByRole("button", { name: "Adicionar fotos" });
    await expect(add).toBeFocused();
    await choose(page, add, { name: "IMG_0001.HEIC", mimeType: "image/heic", buffer: Buffer.from("not a photo") });
    await expect(photos.getByText("Fotos HEIC ainda não são aceitas. Envie em JPG, ou tire um print da foto e envie o print.")).toBeVisible();
    await choose(page, add, photo);
    await expect(photos.getByRole("img", { name: "Foto 1" })).toBeVisible({ timeout: 60_000 });
    await expect(photos.getByText("Capa", { exact: true })).toBeVisible();
  });

  await test.step("9. the deal comes from the record, with its price", async () => {
    await button(page, "Criar negócio").first().click();
    const form = sheet("Novo negócio");
    await newCustomer(form, bruno, "62 90000-0012");
    await expect(form.getByRole("radio", { name: "Comprar", exact: true })).toBeChecked();
    await expect(form.getByLabel("Valor em reais (opcional)")).toHaveValue("450.000,00");
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(page).toHaveURL(/\/negocios\/[0-9a-f-]{36}$/);
    await expect(heading(page, bruno)).toBeVisible();
    await expect(region(page, "Imóvel e valores").getByRole("link", { name: flat })).toBeVisible();
  });

  await test.step("10. the house for rent asks for its owner, who is found by the search", async () => {
    await goTo("Imóveis");
    await register("Locação", "Casa", "Centro", "Aluguel por mês", "2.800,00");
    await expect(heading(page, house)).toBeVisible();
    const missing = page.getByText("Para registrar uma locação, adicione antes um proprietário ao imóvel.").filter({ visible: true });
    await expect(missing).toHaveCount(1);
    await button(page, "Ir para Proprietários").first().click();
    await button(page, "Adicionar proprietário").click();
    const form = sheet("Adicionar proprietário");
    await form.getByLabel("Buscar cliente").fill("Marta");
    await form.getByRole("button", { name: new RegExp(`^${marta}`) }).click();
    await form.getByRole("button", { name: "Salvar" }).click();
    await said("Proprietário adicionado.");
    await expect(form).toBeHidden();
    await expect(missing).toHaveCount(0);
  });

  const rental = region(page, "Locação");
  await test.step("11. the rental, without any payment to show", async () => {
    // At the top of the record, with the row still closed.
    await button(page, "Registrar locação").first().click();
    const form = sheet("Registrar locação");
    const next = form.getByRole("button", { name: "Continuar" });
    await form.getByRole("radio", { name: "Residencial", exact: true }).click();
    await form.getByLabel("Início").fill(`${today.slice(0, 8)}01`);
    await form.getByRole("radio", { name: "Sem prazo" }).click();
    await next.click();
    await expect(form.getByRole("checkbox", { name: marta })).toBeChecked();
    await newCustomer(form, davi, "62 90000-0013");
    await form.getByRole("button", { name: "Cadastrar e incluir" }).click();
    await expect(form.getByRole("button", { name: new RegExp(`^Tirar.*${davi}$`) })).toBeVisible();
    await next.click();
    await expect(form.getByLabel("Aluguel por mês")).toHaveValue("2.800,00");
    await form.getByLabel("Dia do vencimento").fill("5");
    await next.click();
    await expect(form.getByText("Você administra este aluguel?")).toBeVisible();
    await form.getByRole("radio", { name: "Sim", exact: true }).click();
    await form.getByRole("radio", { name: "Passa pela minha conta" }).click();
    await expect(form.getByRole("radio", { name: "Não informar" })).toBeChecked();
    await form.getByRole("button", { name: "Registrar locação" }).click();
    await said("Locação registrada.");
    await expect(form).toBeHidden();
    await said("Alugado");
    await expect(rental.getByText("Passa pela minha conta")).toBeVisible();
    await expect(rental.getByRole("button", { name: "Controlar o mês a mês" })).toHaveCount(0);
  });

  await test.step("12. the rented house leaves the list until Ver todos", async () => {
    await goTo("Imóveis");
    await expect(link(flat)).toBeVisible();
    await expect(link(house)).toHaveCount(0);
    await said("Os vendidos, alugados e fora do mercado não aparecem aqui.");
    await button(page, "Ver todos").click();
    await expect(link(flat)).toBeVisible();
    await expect(link(house)).toBeVisible();
  });

  async function removeProperty() {
    await button(page, "Remover imóvel").click();
    await question.getByRole("button", { name: "Remover imóvel" }).click();
    await said("Imóvel removido.");
    await expect(page).toHaveURL(/\/imoveis(\?|$)/);
  }

  await test.step("the end: the house, the deal, the apartment and the three people", async () => {
    await link(house).click();
    await expect(heading(page, house)).toBeVisible();
    await openAll(page);
    await rental.getByRole("button", { name: /^Mais ações da locação/ }).click();
    await rental.getByRole("button", { name: /^Excluir registro/ }).click();
    await question.getByRole("button", { name: "Excluir registro" }).click();
    await said("Registro da locação excluído.");
    await expect(question).toBeHidden();
    await button(page, new RegExp(`^Tirar deste imóvel.*${marta}$`)).click();
    await question.getByRole("button", { name: "Tirar", exact: true }).click();
    await said("Proprietário removido do imóvel.");
    await removeProperty();

    await goTo("Negócios");
    await link(bruno).click();
    await button(page, "Remover negócio").click();
    await question.getByRole("button", { name: "Remover negócio" }).click();
    await said("Negócio removido.");

    await goTo("Imóveis");
    await link(flat).click();
    await removeProperty();

    for (const name of [marta, bruno, davi]) {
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
