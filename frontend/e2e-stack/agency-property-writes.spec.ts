import { randomUUID } from "node:crypto";
import type { BrowserContext, Locator, Page } from "@playwright/test";
import { businessDate } from "../components/shared/business-date";
import { choose, photosOf, picture } from "./files";
import { button, call, expect, get, heading, joinAccount, newPhone, region, signUpAgency, test, type Schemas } from "./test";

test.describe.configure({ timeout: 240_000 });

type Property = Schemas["PropertyDto"];

const [owner, tenant] = ["Olga Inventada", "Tomás Inventado"].map((name) => ({ name, whatsapp: newPhone() }));
const title = "Casa, Setor Inventado";
const signed = picture("autorizacao-inventada.png");
const dialog = (page: Page, name: string) => page.getByRole("dialog", { name });

async function save(page: Page, name: string, message: string, submit = "Salvar") {
  await dialog(page, name).getByRole("button", { name: submit, exact: true }).click();
  await expect(page.getByText(message).first()).toBeVisible();
  await expect(dialog(page, name)).toBeHidden();
}

/** Somebody who is not in Clientes yet. Of an agency, the form also asks who brought them. */
async function registerNew(form: Locator, person: { name: string; whatsapp: string }, submit: string) {
  await form.getByLabel("Buscar cliente").fill(person.name);
  await form.getByRole("button", { name: "Cadastrar novo cliente" }).click();
  await expect(form.getByLabel("Nome", { exact: true })).toHaveValue(person.name);
  await form.getByLabel("WhatsApp", { exact: true }).fill(person.whatsapp);
  await form.getByRole("button", { name: submit, exact: true }).click();
  const question = form.getByRole("group", { name: "Quem trouxe este cliente?" });
  await expect(question.getByRole("radio", { name: "Eu trouxe" })).not.toBeChecked();
  await question.getByRole("radio", { name: "Eu trouxe" }).click();
}

/** Everything that the API answers to this page, for what may never leave the server. */
function answersTo(page: Page) {
  const answers: Promise<string>[] = [];
  page.on("response", (response) => {
    if (response.url().includes("/api/")) answers.push(response.text().catch(() => ""));
  });
  return async () => (await Promise.all(answers)).join();
}

test("a broker registers a property of the agency with its owner, photo, authorization and rental, and the team only reads the overview", async ({
  context,
  newContext,
}) => {
  const [bruno, caio, dora] = [await newContext(), await newContext(), await newContext()];
  const ana = await signUpAgency(context, "Ana");
  const captor = (await joinAccount(context, bruno, "Bruno", "broker")).name;
  await joinAccount(context, caio, "Caio", "broker");
  await joinAccount(context, dora, "Dora", "assistant");
  const page = await bruno.newPage();

  await test.step("registers it, and has to say to whom the owner gave the authorization", async () => {
    await page.goto("/imoveis");
    await button(page, "Cadastrar imóvel").first().click();
    const form = dialog(page, "Cadastrar imóvel");
    await form.getByRole("radio", { name: "Venda e locação" }).click();
    await form.getByLabel("Categoria").selectOption("Casa");
    await form.getByLabel("Estado (UF)").selectOption("GO");
    await form.getByLabel("Cidade").fill("Goiânia");
    await form.getByLabel("Bairro").fill("Setor Inventado");
    await form.getByLabel("Preço de venda (opcional)").fill("500000");
    await form.getByLabel("Aluguel por mês (opcional)").fill("2500");
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(form.getByText("Escolha para quem foi a autorização.")).toBeVisible();
    await form.getByRole("radio", { name: /^Imobiliária/ }).click();
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Imóvel cadastrado: IM-0001.")).toBeVisible();
    await expect(heading(page, title)).toBeFocused();
    await expect(region(page, "Captação")).toContainText("Imobiliária");
    await expect(region(page, "Captação")).toContainText(`${captor} (você)`);
  });
  const id = new URL(page.url()).pathname.split("/").at(-1)!;
  const property = (by: BrowserContext) => get<Property>(by, `/properties/${id}`);

  await test.step("adds the owner, a new customer that the broker brought", async () => {
    const owners = region(page, "Proprietários");
    await owners.getByRole("button", { name: "Adicionar proprietário" }).click();
    const form = dialog(page, "Adicionar proprietário");
    await registerNew(form, owner, "Salvar");
    await save(page, "Adicionar proprietário", "Proprietário adicionado.");
    await expect(owners.getByRole("link", { name: owner.name })).toBeVisible();
  });

  await test.step("sends a photo, which the server prepares", async () => {
    const photos = region(page, "Fotos");
    const files = await photosOf(bruno, "tomato");
    const [chooser] = await Promise.all([
      page.waitForEvent("filechooser"),
      photos.getByRole("button", { name: "Adicionar fotos" }).click(),
    ]);
    await chooser.setFiles(files);
    await expect(photos.getByText("Envio terminado.", { exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(photos.getByRole("img", { name: "Foto 1", exact: true })).toBeVisible({ timeout: 60_000 });
  });

  await test.step("registers the authorization with its file", async () => {
    const section = region(page, "Autorização para anunciar");
    await section.getByRole("button", { name: "Registrar autorização" }).click();
    const form = dialog(page, "Registrar autorização");
    await expect(form.getByRole("checkbox", { name: owner.name })).toBeChecked();
    await form.getByLabel("A quem foi dada").fill("Imobiliária Inventada");
    await form.getByRole("radio", { name: "Venda e locação" }).click();
    await form.getByLabel("Início").fill(businessDate());
    await form.getByRole("radio", { name: "Prazo indeterminado" }).click();
    await form.getByRole("radio", { name: "Não", exact: true }).click();
    await choose(page, form.getByRole("button", { name: /^Arquivo assinado \(opcional\)/ }), signed);
    await expect(form.getByText(`${signed.name} (3 MB)`)).toBeVisible();
    await save(page, "Registrar autorização", "Autorização registrada.");
    await expect(section.getByText("Em vigor", { exact: true })).toBeVisible();
    await expect(section.getByText(signed.name)).toBeVisible();
  });

  await test.step("registers the rental", async () => {
    const section = region(page, "Locação");
    await section.getByRole("button", { name: "Registrar locação" }).click();
    const form = dialog(page, "Registrar locação");
    await form.getByRole("radio", { name: "Residencial" }).click();
    await form.getByLabel("Início").fill(businessDate());
    await form.getByRole("radio", { name: "Sem prazo" }).click();
    await expect(form.getByRole("checkbox", { name: owner.name })).toBeChecked();
    await registerNew(form, tenant, "Cadastrar e incluir");
    await form.getByRole("button", { name: "Cadastrar e incluir" }).click();
    await expect(form.getByRole("button", { name: /^Tirar.*Tomás Inventado$/ })).toBeVisible();
    await expect(form.getByLabel("Aluguel por mês")).toHaveValue("2.500,00");
    await form.getByLabel("Dia do vencimento").fill("10");
    await form.getByRole("radio", { name: "Não", exact: true }).click();
    await save(page, "Registrar locação", "Locação registrada.", "Registrar locação");
    await expect(section.getByRole("link", { name: tenant.name })).toBeVisible();
    expect((await property(bruno)).status).toBe("rented");
  });

  await test.step("the owner of the agency reads all of it and changes the price", async () => {
    const ofAna = await context.newPage();
    await ofAna.goto(`/imoveis/${id}`);
    await expect(region(ofAna, "Captação")).toContainText(captor);
    await expect(region(ofAna, "Proprietários")).toContainText(owner.name);
    await expect(region(ofAna, "Locação")).toContainText(tenant.name);
    await button(ofAna, "Editar Preços").click();
    await dialog(ofAna, "Editar Preços").getByLabel("Preço de venda").fill("480000");
    await save(ofAna, "Editar Preços", "Dados salvos.");
    expect((await property(bruno)).sale_price_cents).toBe(48_000_000);

    await page.reload();
    await expect(region(page, "Preços")).toContainText("R$ 480.000,00");
    const change = region(page, "Histórico").getByRole("listitem").filter({ hasText: "R$ 480.000,00" });
    await expect(change).toContainText(ana.name);
    await expect(button(page, "Editar Preços")).toBeVisible();
  });

  await test.step("a colleague reads the new price and nothing of the people, and changes nothing", async () => {
    const ofCaio = await caio.newPage();
    const toCaio = answersTo(ofCaio);
    await ofCaio.goto("/imoveis?situacao=todas");
    await ofCaio.getByRole("main").getByRole("link", { name: title }).click();
    await expect(heading(ofCaio, title)).toBeVisible();
    await expect(region(ofCaio, "Preços")).toContainText("R$ 480.000,00");
    await expect(region(ofCaio, "Localização")).toContainText(`fale com ${captor}.`);
    for (const name of ["Fotos", "Proprietários", "Autorização para anunciar", "Locação", "Histórico"]) await expect(region(ofCaio, name)).toHaveCount(0);
    await expect(ofCaio.getByRole("button", { name: /^(Editar|Mudar situação|Remover imóvel)/ })).toHaveCount(0);
    const answered = await toCaio();
    for (const secret of [owner.name, owner.whatsapp, tenant.name, tenant.whatsapp, signed.name]) expect(answered).not.toContain(secret);

    for (const part of ["", "/owners", "/photos", "/authorizations", "/rentals", "/history"]) {
      expect((await call(caio, "GET", `/properties/${id}${part}`)).status, part).toBe(404);
    }
    const { version } = await property(bruno);
    const refused = await call(caio, "PUT", `/properties/${id}/owners`, { version, contact_ids: [] });
    expect([403, 404]).toContain(refused.status);
    expect(JSON.stringify((await call(bruno, "GET", `/properties/${id}/owners`)).body)).toContain(owner.name);
  });

  await test.step("an assistant finds no way to register one, neither by the address nor by the API", async () => {
    const ofDora = await dora.newPage();
    await ofDora.goto("/imoveis?novo=1&situacao=todas");
    await expect(ofDora.getByRole("main").getByRole("link", { name: title })).toBeVisible();
    await expect(ofDora.getByRole("button", { name: "Cadastrar imóvel" })).toHaveCount(0);
    await expect(ofDora.getByRole("dialog")).toHaveCount(0);
    const body: Schemas["RegisterPropertyBody"] = {
      action_id: randomUUID(), belongs_to: "agency", purpose: "sale", category: "house", state: "GO", city: "Goiânia", district: "Centro",
    };
    expect((await call(dora, "POST", "/properties", body)).status).toBe(403);
    const all = await get<Schemas["PropertySummaryDto"][]>(context, "/properties?status=all");
    expect(all.map((saved) => saved.id)).toEqual([id]);
  });
});
