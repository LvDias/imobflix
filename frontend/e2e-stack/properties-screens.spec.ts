import { expectAccessible } from "../e2e/axe";
import { openAll } from "../e2e/record-rows";
import { button, expect, get, heading, newPhone, signUpOwner, test, type Schemas } from "./test";

test.describe.configure({ timeout: 180_000 });

test("a property goes from the registration with only what is required to sold, removed and restored", async ({ page, context }) => {
  const ana = await signUpOwner(context, "Ana");
  const owner = "Rui Inventado";
  await page.emulateMedia({ reducedMotion: "reduce" });
  const sheet = (name: string) => page.getByRole("dialog", { name });
  const section = (name: string) => page.getByRole("region", { name, exact: true }).filter({ visible: true });
  const save = async (name: string, message = "Dados salvos.") => {
    await sheet(name).getByRole("button", { name: "Salvar" }).click();
    await expect(sheet(name)).toBeHidden();
    await expect(page.getByText(message).first()).toBeVisible();
  };
  const edit = async (name: string) => {
    await button(page, `Editar ${name}`).click();
    return sheet(`Editar ${name}`);
  };

  await page.goto("/");
  await page.getByRole("navigation", { name: "Principal" }).getByRole("link", { name: "Imóveis" }).click();
  await expect(page.getByText("Nenhum imóvel ainda")).toBeVisible();

  await test.step("registers with only what is required", async () => {
    await page.getByRole("button", { name: "Cadastrar imóvel" }).first().click();
    const form = sheet("Cadastrar imóvel");
    await form.getByRole("radio", { name: "Venda", exact: true }).click();
    await form.getByRole("radio", { name: "Apartamento", exact: true }).click();
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByLabel("Estado (UF)").fill("GO");
    await form.getByLabel("Cidade").fill("Goiânia");
    await form.getByLabel("Bairro").fill("Setor Bueno");
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Imóvel cadastrado: IM-0001.")).toBeVisible();
    await expect(heading(page, "Apartamento, Setor Bueno")).toBeFocused();
    await expect(page).toHaveURL(/\/imoveis\/[0-9a-f-]{36}$/);
    await expect(page.getByText("Preço não informado").filter({ visible: true })).toHaveCount(1);
  });
  const record = page.url();

  await test.step("completes from what is missing", async () => {
    await button(page, "Faltam 7 dados").click();
    await button(page, "Área").click();
    const features = sheet("Editar Características");
    await expect(features.getByLabel("Área privativa (m²)")).toBeFocused();
    await features.getByLabel("Área privativa (m²)").fill("82,5");
    await features.getByLabel("Quartos").fill("3");
    await features.getByLabel("Andar", { exact: true }).fill("0");
    await expect(features.getByText("Título: Apartamento de 3 quartos, Setor Bueno")).toBeVisible();
    await save("Editar Características");
    await expect(heading(page, "Apartamento de 3 quartos, Setor Bueno")).toBeVisible();
    await expect(section("Características")).toContainText("Térreo");

    await button(page, "CEP e número").click();
    const location = sheet("Editar Localização");
    await expect(location.getByLabel("CEP")).toBeFocused();
    await location.getByLabel("CEP").fill("74000000");
    await location.getByLabel("Rua").fill("Rua Inventada");
    await location.getByLabel("Número").fill("10");
    await location.getByRole("button", { name: "Pontos de referência (opcional)" }).click();
    await location.getByLabel("Ponto 1").fill("A 200 m do parque");
    await save("Editar Localização");
    await expect(section("Localização")).toContainText("74000-000");

    await button(page, "Descrição").click();
    await sheet("Editar Descrição").getByLabel("Descrição").fill("Sol da manhã.\nVaranda.");
    await save("Editar Descrição");
    await button(page, "Preço").click();
    await sheet("Editar Preços").getByLabel("Preço de venda").fill("650000");
    await save("Editar Preços");
    await expect(button(page, "Faltam 2 dados")).toBeVisible();
    await expect(section("Falta preencher").getByRole("listitem")).toHaveText(["Fotos", "Proprietário"]);
    await expect(button(page, "Ver histórico de preços")).toHaveCount(0);
  });

  await test.step("the owner is missing too, registered on the property", async () => {
    await section("Falta preencher").getByRole("button", { name: "Proprietário" }).click();
    await expect(button(page, "Adicionar proprietário")).toBeFocused();
    await page.keyboard.press("Enter");
    const adding = sheet("Adicionar proprietário");
    await adding.getByLabel("Buscar cliente").fill(owner);
    await adding.getByRole("button", { name: "Cadastrar novo cliente" }).click();
    await expect(adding.getByLabel("Nome")).toHaveValue(owner);
    await adding.getByLabel("WhatsApp").fill(newPhone());
    await save("Adicionar proprietário", "Proprietário adicionado.");
    await expect(section("Proprietários").getByRole("listitem")).toHaveCount(1);
    await expect(section("Falta preencher").getByRole("listitem")).toHaveText(["Fotos"]);
    await expect(section("Histórico")).toContainText("Proprietários alterados");

    await section("Proprietários").getByRole("link", { name: owner, exact: true }).click();
    await expect(heading(page, owner)).toBeVisible();
    await section("Imóveis").getByRole("link", { name: "Apartamento de 3 quartos, Setor Bueno" }).click();
    await expect(page).toHaveURL(record);
    await openAll(page);
    await expect(section("Proprietários").getByRole("link", { name: owner, exact: true })).toBeVisible();
  });

  await test.step("changes the price twice", async () => {
    for (const price of ["630000", "610000"]) {
      const prices = await edit("Preços");
      await prices.getByLabel("Preço de venda").fill(price);
      await save("Editar Preços");
    }
    await button(page, "Ver histórico de preços").click();
    const rows = sheet("Histórico de preços").getByRole("listitem");
    await expect(rows).toHaveCount(3);
    await expect(rows.nth(0)).toContainText("R$ 630.000,00 → para R$ 610.000,00");
    await expect(rows.nth(1)).toContainText("R$ 650.000,00 → para R$ 630.000,00");
    await expect(rows.nth(2)).toContainText("Preço informado: R$ 650.000,00");
    await expect(rows.nth(2)).toContainText(ana.name);
    await page.keyboard.press("Escape");
    await expect(section("Histórico")).toContainText("Localização alterada");
    await expect(section("Histórico")).not.toContainText("Rua Inventada");
    for (const width of [360, 1280]) {
      await page.setViewportSize({ width, height: 800 });
      await expectAccessible(page, width);
    }
  });

  await test.step("warns about what leaves with the category, and about the same address", async () => {
    const purpose = await edit("Finalidade e título");
    await purpose.getByLabel("Categoria").selectOption("Lote");
    await expect(purpose.getByText("Ao salvar, estes dados saem: área privativa, quartos e andar.")).toBeVisible();
    await purpose.getByLabel("Categoria").selectOption("Loft");
    await save("Editar Finalidade e título");
    await expect(heading(page, "Loft de 3 quartos, Setor Bueno")).toBeVisible();

    await page.goto("/imoveis?novo=1");
    const form = sheet("Cadastrar imóvel");
    await form.getByRole("radio", { name: "Locação", exact: true }).click();
    await form.getByRole("radio", { name: "Casa", exact: true }).click();
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByLabel("Estado (UF)").fill("GO");
    await form.getByLabel("Cidade").fill("Goiânia");
    await form.getByLabel("Bairro").fill("Centro");
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByLabel("Aluguel por mês").fill("2500");
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(heading(page, "Casa, Centro")).toBeVisible();
    await openAll(page);
    const location = await edit("Localização");
    await location.getByLabel("CEP").fill("74000000");
    await location.getByLabel("Número").fill("10");
    await location.getByRole("button", { name: "Salvar" }).click();
    const question = location.getByRole("group", { name: "Este imóvel já está cadastrado?" });
    await expect(question.getByRole("link", { name: /^IM-0001, Loft de 3 quartos, Setor Bueno/ })).toBeVisible();
    await location.getByRole("button", { name: "Salvar mesmo assim" }).click();
    await expect(location).toBeHidden();
  });

  const table = page.getByRole("table", { name: "Imóveis" });
  await test.step("finds it by filter", async () => {
    await page.goto("/imoveis");
    await expect(table.getByRole("link")).toHaveCount(2);
    await button(page, "Filtros").click();
    const filters = sheet("Filtros");
    await filters.getByLabel("Finalidade").selectOption("Venda");
    await filters.getByLabel("Cidade").selectOption("Goiânia");
    await filters.getByLabel("Bairro").selectOption("Setor Bueno");
    await filters.getByLabel("Quartos").selectOption("3 ou mais");
    await filters.getByLabel("Preço de").fill("600000");
    await filters.getByRole("button", { name: "Ver resultados" }).click();
    await expect(page).toHaveURL(/de=60000000/);
    await expect(table.getByRole("link")).toHaveText(["Loft de 3 quartos, Setor Bueno"]);
    await expect(table).toContainText("R$ 610.000,00");
    await page.getByRole("searchbox").fill("IM-0002");
    await expect(page.getByText("Nada encontrado com estes filtros")).toBeVisible();
    await button(page, "Limpar filtros").click();
    await page.getByRole("searchbox").fill("im-0001");
    await expect(table.getByRole("link")).toHaveCount(1);
  });

  await test.step("marks it as sold, which takes it from the market", async () => {
    await table.getByRole("link").click();
    await expect(page).toHaveURL(record);
    await button(page, "Mudar situação").click();
    await expect(sheet("Mudar situação").getByRole("radio", { name: "Alugado" })).toHaveCount(0);
    await sheet("Mudar situação").getByRole("radio", { name: "Vendido" }).click();
    await save("Mudar situação", "Situação alterada para Vendido.");
    await expect(section("Histórico")).toContainText("Situação alterada de Disponível para Vendido");
    await page.goto("/imoveis");
    await expect(table.getByRole("link")).toHaveText(["Casa, Centro"]);
    await page.getByLabel("Situação").selectOption("Vendido");
    await expect(table.getByRole("link")).toHaveText(["Loft de 3 quartos, Setor Bueno"]);
  });

  await test.step("removes and restores it", async () => {
    await table.getByRole("link").click();
    await button(page, "Remover imóvel").click();
    const question = page.getByRole("alertdialog", { name: "Remover IM-0001?" });
    await question.getByRole("button", { name: "Remover imóvel" }).click();
    await expect(page.getByText("Imóvel removido.", { exact: true })).toBeVisible();
    // The list as it was, with its filter.
    await expect(page).toHaveURL(/\/imoveis\?situacao=vendido$/);
    await expect(page.getByText("Nada encontrado com estes filtros")).toBeVisible();
    await page.goto(record);
    await expect(heading(page, "Não encontramos este imóvel")).toBeVisible();

    await page.goto("/imoveis");
    await page.getByRole("link", { name: "Imóveis removidos" }).click();
    await expect(page.getByText(`por ${ana.name}`)).toBeVisible();
    await expectAccessible(page, 1280);
    await button(page, "Restaurar IM-0001").click();
    await expect(page.getByText("Nenhum imóvel removido")).toBeVisible();
    await button(page, "Abrir").click();
    await expect(page).toHaveURL(record);
    await expect(heading(page, "Loft de 3 quartos, Setor Bueno")).toBeVisible();
    await expect(section("Preços")).toContainText("R$ 610.000,00");
    await expect(section("Histórico")).toContainText("Imóvel restaurado");
  });

  const saved = await get<Schemas["PropertyDto"]>(context, `/properties/${record.split("/").at(-1)}`);
  expect(saved).toMatchObject({ status: "sold", sale_price_cents: 61_000_000, bedrooms: 3, missing: [] });
});
