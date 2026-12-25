import { randomUUID } from "node:crypto";
import type { BrowserContext, Locator, Page } from "@playwright/test";
import { businessDate } from "../components/shared/business-date";
import { choose, photosOf, picture } from "./files";
import { openAll } from "../e2e/record-rows";
import { button, call, expect, get, heading, joinAccount, newPhone, region, send, signUpAgency, test, type Schemas } from "./test";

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

/** The only photo of the property that is open, after the server prepared it. */
async function sendPhoto(page: Page, color: string) {
  const photos = region(page, "Fotos");
  const files = await photosOf(page.context(), color);
  const [chooser] = await Promise.all([
    page.waitForEvent("filechooser"),
    photos.getByRole("button", { name: "Adicionar fotos" }).click(),
  ]);
  await chooser.setFiles(files);
  await expect(photos.getByText("Envio terminado.", { exact: true })).toBeVisible({ timeout: 30_000 });
  await expect(photos.getByRole("img", { name: "Foto 1", exact: true })).toBeVisible({ timeout: 60_000 });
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
  const [bruno, caio] = [await newContext(), await newContext()];
  const ana = await signUpAgency(context, "Ana");
  const captor = (await joinAccount(context, bruno, "Bruno", "broker")).name;
  await joinAccount(context, caio, "Caio", "broker");
  const page = await bruno.newPage();

  await test.step("registers it, and has to say to whom the owner gave the authorization", async () => {
    await page.goto("/imoveis");
    await button(page, "Cadastrar imóvel").first().click();
    const form = dialog(page, "Cadastrar imóvel");
    await form.getByRole("button", { name: "Continuar" }).click();
    await expect(form.getByText("Escolha para quem foi a autorização.")).toBeVisible();
    await form.getByRole("radio", { name: /^Imobiliária/ }).click();
    await form.getByRole("radio", { name: "Venda e locação" }).click();
    await form.getByRole("radio", { name: "Casa", exact: true }).click();
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByLabel("Estado (UF)").fill("GO");
    await form.getByLabel("Cidade").fill("Goiânia");
    await form.getByLabel("Bairro").fill("Setor Inventado");
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByLabel("Preço de venda").fill("500000");
    await form.getByLabel("Aluguel por mês").fill("2500");
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Imóvel cadastrado: IM-0001.")).toBeVisible();
    await expect(heading(page, title)).toBeFocused();
    await openAll(page);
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
    await expect(owners.getByRole("link", { name: owner.name, exact: true })).toBeVisible();
  });

  await test.step("sends a photo, which the server prepares", () => sendPhoto(page, "tomato"));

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
    // Above the list, one more line for each purpose says the same.
    const registered = section.getByRole("listitem").filter({ has: page.getByRole("heading", { name: "Venda e locação" }) });
    await expect(registered.getByText("Em vigor", { exact: true })).toBeVisible();
    await expect(registered.getByText(signed.name)).toBeVisible();
  });

  await test.step("registers the rental", async () => {
    const section = region(page, "Locação");
    await section.getByRole("button", { name: "Registrar locação" }).click();
    const form = dialog(page, "Registrar locação");
    await form.getByRole("radio", { name: "Residencial" }).click();
    await form.getByLabel("Início").fill(businessDate());
    await form.getByRole("radio", { name: "Sem prazo" }).click();
    await form.getByRole("button", { name: "Continuar" }).click();
    await expect(form.getByRole("checkbox", { name: owner.name })).toBeChecked();
    await registerNew(form, tenant, "Cadastrar e incluir");
    await form.getByRole("button", { name: "Cadastrar e incluir" }).click();
    await expect(form.getByRole("button", { name: /^Tirar.*Tomás Inventado$/ })).toBeVisible();
    await form.getByRole("button", { name: "Continuar" }).click();
    await expect(form.getByLabel("Aluguel por mês")).toHaveValue("2.500,00");
    await form.getByLabel("Dia do vencimento").fill("10");
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByRole("radio", { name: "Não", exact: true }).click();
    await save(page, "Registrar locação", "Locação registrada.", "Registrar locação");
    await expect(section.getByRole("link", { name: tenant.name })).toBeVisible();
    expect((await property(bruno)).status).toBe("rented");
  });

  await test.step("the owner of the agency reads all of it and changes the price", async () => {
    const ofAna = await context.newPage();
    await ofAna.goto(`/imoveis/${id}`);
    await openAll(ofAna);
    await expect(region(ofAna, "Captação")).toContainText(captor);
    await expect(region(ofAna, "Proprietários")).toContainText(owner.name);
    await expect(region(ofAna, "Locação")).toContainText(tenant.name);
    await button(ofAna, "Editar Preços").click();
    await dialog(ofAna, "Editar Preços").getByLabel("Preço de venda").fill("480000");
    await save(ofAna, "Editar Preços", "Dados salvos.");
    expect((await property(bruno)).sale_price_cents).toBe(48_000_000);

    await page.reload();
    await openAll(page);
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
});

test("the captor is told once which parts of their own property the owner of the agency changed, and never a value", async ({
  context,
  newContext,
}) => {
  const [bruno, caio] = [await newContext(), await newContext()];
  const ana = await signUpAgency(context, "Ana");
  await joinAccount(context, bruno, "Bruno", "broker");
  const colleague = await joinAccount(context, caio, "Caio", "broker");
  const members = await get<Schemas["MemberDto"][]>(context, "/members?per_page=100");
  const idOf = (person: { name: string }) => members.find(({ name }) => name === person.name)!.id;
  const actor_id = idOf(ana);
  const register = (belongs_to: Schemas["PropertyBelongsToDto"], title: string) =>
    send<Property>(bruno, "POST", "/properties", {
      action_id: randomUUID(),
      belongs_to,
      title,
      purpose: "sale",
      category: "house",
      state: "GO",
      city: "Goiânia",
      district: "Setor Inventado",
      sale_price_cents: 50_000_000,
    });
  const own = await register("captor", "Casa do captador");
  const ofAgency = await register("agency", "Casa da imobiliária");
  const changePrice = async (by: BrowserContext, id: string, sale_price_cents: number) => {
    const { version } = await get<Property>(by, `/properties/${id}`);
    await send(by, "PATCH", `/properties/${id}`, { version, sale_price_cents });
  };
  const notices = (by: BrowserContext) => get<Schemas["OwnerNoticeDto"][]>(by, "/owner-notices?per_page=100");

  // Neither of these tells anybody. They come first: when the notice below arrives, their turn is over.
  await test.step("the captor changes their own property, and the owner of the agency changes one of the agency", async () => {
    const page = await bruno.newPage();
    await page.goto(`/imoveis/${own.id}`);
    await openAll(page);
    await sendPhoto(page, "tomato");
    await changePrice(bruno, own.id, 51_000_000);
    await changePrice(context, ofAgency.id, 47_000_000);
  });

  await test.step("the owner of the agency changes the price and the photo of the property of the captor", async () => {
    await changePrice(context, own.id, 48_765_400);
    const page = await context.newPage();
    await page.goto(`/imoveis/${own.id}`);
    await openAll(page);
    const photos = region(page, "Fotos");
    await photos.getByRole("button", { name: "Mudar foto 1" }).click();
    await photos.getByRole("button", { name: "Remover foto 1" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Remover foto" }).click();
    await expect(page.getByText("Foto removida.")).toBeVisible();
    await expect(photos.getByRole("img")).toHaveCount(0);
    await sendPhoto(page, "royalblue");
  });

  await test.step("the captor reads one notice, with the parts and nothing else", async () => {
    // The whole answer: a value would be one more field.
    const expected = {
      id: expect.any(String),
      kind: "property_edited",
      actor_id,
      left_deal: false,
      occurred_at: expect.any(String),
      is_seen: false,
      waits_in_departures: false,
      about: null,
      property: {
        property_id: own.id,
        code: own.code,
        title: "Casa do captador",
        is_property_removed: false,
        sections: ["price", "photos"],
      },
    };
    await expect.poll(() => notices(bruno), { timeout: 30_000 }).toEqual([expected]);
  });

  await test.step("nobody else is told", async () => {
    for (const by of [context, caio]) expect(await notices(by)).toEqual([]);
  });

  const page = await bruno.newPage();
  const changed = "Imóvel alterado: preço, fotos";
  const shown = `${own.code} · Casa do captador`;
  await test.step("reads it on the first page and in Avisos, and the link opens the property", async () => {
    await page.goto("/");
    const block = region(page, "Avisos novos (1)");
    await expect(block.getByText(changed, { exact: true })).toBeVisible();
    await expect(block.getByRole("link", { name: shown })).toBeVisible();
    await block.getByRole("link", { name: "Ver avisos" }).click();
    await expect(heading(page, "Avisos")).toBeVisible();
    const notice = page.getByRole("main").getByRole("listitem").filter({ hasText: changed });
    await expect(notice).toContainText("Novo");
    await expect(notice).toContainText(ana.name);
    await expect(notice).not.toContainText("487.654");
    await expect.poll(async () => (await notices(bruno)).map(({ is_seen }) => is_seen)).toEqual([true]);
    await notice.getByRole("link", { name: shown }).click();
    await expect(heading(page, "Casa do captador")).toBeVisible();
    await expect(region(page, "Preços")).toContainText("R$ 487.654,00");
  });

  await test.step("once somebody else is the captor, the notice says nothing of the property", async () => {
    const requests = `/properties/${own.id}/side-requests`;
    await send(bruno, "POST", requests, { belongs_to: "agency" });
    const [request] = await get<Schemas["PropertySideRequestDto"][]>(context, `/properties/side-requests?property_id=${own.id}`);
    await send(context, "POST", `${requests}/${request!.id}/accept`);
    const { version } = await get<Property>(context, `/properties/${own.id}`);
    await send(context, "PUT", `/properties/${own.id}/captor`, { member_id: idOf(colleague), version });

    // The property that was open learns it when it is looked at, and the list read before leaves the memory with it.
    await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
    await expect(page.getByText("Você não é mais o captador deste imóvel.")).toBeVisible();
    // Held, so that only what the page still had could be drawn.
    let answer = () => {};
    const held = new Promise<void>((resolve) => (answer = resolve));
    await page.route("**/api/owner-notices*", async (route) => {
      await held;
      await route.continue();
    });
    await page.goBack();
    await expect(heading(page, "Avisos")).toBeVisible();
    await expect(page.getByRole("link", { name: shown })).toHaveCount(0);
    answer();
    const notice = page.getByRole("main").getByRole("listitem").filter({ hasText: "Imóvel que não está mais disponível para você" });
    await expect(notice).toContainText("Imóvel alterado");
    await expect(notice).not.toContainText(/preço|fotos/);
    await expect(notice.getByRole("link")).toHaveCount(0);
    expect(await notices(bruno)).toMatchObject([{ kind: "property_edited", property: null }]);
  });
});
