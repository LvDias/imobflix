import type { BrowserContext, Page } from "@playwright/test";
import { businessDate } from "../components/shared/business-date";
import { databaseDump, endContestTerm, newCpf, storeAgencyProperty, webUrl, withErasuresApplied } from "./stack";
import { openAll } from "../e2e/record-rows";
import { address, button, call, expect, get, heading, joinAccount, newPhone, region, send, shownAccount, signUpAgency, test, type Schemas } from "./test";

test.describe.configure({ timeout: 240_000 });
// A skipped case proves nothing, so a stack without it fails here.
test.beforeAll(() => {
  if (process.env.AGENCY_PROPERTIES_ENABLED !== "true") throw new Error("AGENCY_PROPERTIES_ENABLED must be true here and in the stack, as `make e2e-stack` does");
});

type Contact = Schemas["ContactDto"];
type Deal = Schemas["DealDto"];
type Erasure = Schemas["ErasureDto"];

const title = "Casa Inventada do Lago";
const street = "Rua Inventada do Segredo";
const unavailable = "O imóvel ligado não está mais disponível para você. Os dados do negócio continuam.";
const askCaptor = "Confira com quem capta o imóvel se o proprietário precisa entrar neste negócio.";

const register = (by: BrowserContext, name: string) =>
  send<Contact>(by, "POST", "/contacts", {
    name,
    whatsapp: newPhone(),
    ownership: "me",
    document: { type: "cpf", value: newCpf() },
    rg: "1234567",
    ...address,
  });

const dealOf = (by: BrowserContext, id: string) => get<Deal>(by, `/deals/${id}`);

async function erasureOf(by: BrowserContext, contactId: string) {
  const found = await get<Erasure[]>(by, `/erasure-requests?contact_id=${contactId}`);
  expect(found).toHaveLength(1);
  return found[0]!;
}

/** Everything that the API answers to this page, for what may never leave the server. */
function answersTo(page: Page) {
  const answers: Promise<string>[] = [];
  page.on("response", (response) => {
    if (response.url().includes("/api/")) answers.push(response.text().catch(() => ""));
  });
  return async () => (await Promise.all(answers)).join();
}

/** Ana's agency, with a property of it that Bruno captured, of a customer he brought. Caio reads only its overview. */
async function signUpTeam(ana: BrowserContext, newContext: () => Promise<BrowserContext>, street: string) {
  const [bruno, caio] = [await newContext(), await newContext()];
  const { password } = await signUpAgency(ana, "Ana");
  const captor = await joinAccount(ana, bruno, "Bruno", "broker");
  const seller = await joinAccount(ana, caio, "Caio", "broker");
  const workspace = (await get<Schemas["CurrentUserDto"]>(ana, "/me")).workspace!.id;
  const members = await get<Schemas["MemberDto"][]>(ana, "/members?per_page=100");
  const owner = await register(bruno, "Olga Inventada");
  const storeHouse = (number: number, house: { owner: string; title: string; street: string }) =>
    storeAgencyProperty(workspace, number, {
      belongs_to: "agency",
      captor: members.find(({ name }) => name === captor.name)!.id,
      notes: "Anotação inventada",
      ...house,
    });
  const house = storeHouse(1, { owner: owner.id, title, street });
  return { bruno, caio, captor, seller, members, owner, house, storeHouse, password };
}

/** With what leaves of the properties, as the page sends what it showed. */
async function askToErase(by: BrowserContext, contactId: string, current_password: string) {
  const items = await get<Schemas["ErasureItemsDto"]>(by, `/contacts/${contactId}/erasure-items`);
  const multipart = new FormData();
  multipart.append("reason", "A pessoa pediu");
  multipart.append("current_password", current_password);
  for (const one of items.properties) if (!one.has_other_owners) multipart.append("erased_property_ids", one.id);
  for (const id of items.erased_property_authorizations.flatMap(({ ids }) => ids)) multipart.append("erased_authorization_ids", id);
  for (const { id } of items.erased_rental_files) multipart.append("erased_rental_file_ids", id);
  const asked = await by.request.post(`${webUrl}/api/contacts/${contactId}/erasure-requests`, {
    headers: { Origin: webUrl, ...(await shownAccount(by)) },
    multipart,
  });
  expect(asked.status(), await asked.text()).toBe(201);
}

/** From the first page to the question about the closed deal. */
async function openQuestion(page: Page, owner: Contact) {
  await page.goto("/");
  const row = page.getByRole("region", { name: /^Pedidos para apagar dados/ }).getByRole("listitem").filter({ hasText: owner.name });
  await row.getByRole("link", { name: /^Responder/ }).click();
  await expect(page).toHaveURL(`${webUrl}/clientes/${owner.id}`);
  await expect(page.getByText(/o cliente participou dele ou era proprietário do imóvel\./)).toBeVisible();
  await button(page, "Responder").click();
  const answer = page.getByRole("dialog", { name: "Responder sobre o negócio fechado" });
  await expect(answer.getByRole("link", { name: title })).toBeVisible();
  return answer;
}

test("a broker sells the property of a colleague without learning of the request to erase its owner", async ({ context, newContext }) => {
  const { bruno, caio, captor, owner, house, storeHouse, password } = await signUpTeam(context, newContext, street);
  const [buyer, other] = [await register(caio, "Bia Inventada"), await register(caio, "Davi Inventado")];
  // Nobody asked to erase the owner of this one.
  const hidden = { owner: (await register(bruno, "Nara Inventada")).id, title: "Sobrado Inventado da Serra", street: "Rua Inventada da Serra" };
  const hiddenHouse = storeHouse(2, hidden);

  await test.step("the owner of the agency asks to erase who owns the property", async () => {
    await askToErase(context, owner.id, password);
    expect(await erasureOf(context, owner.id)).toMatchObject({ status: "open", waits_for_answer: false });
  });

  const [ofAna, ofCaio] = [await context.newPage(), await caio.newPage()];
  const toCaio = answersTo(ofCaio);
  const sheet = ofCaio.getByRole("dialog");

  const sold = await test.step("the colleague, who reads only the overview, creates a deal from the property", async () => {
    await ofCaio.goto(`/imoveis/${house}`);
    await expect(heading(ofCaio, title)).toBeVisible();
    await expect(region(ofCaio, "Proprietários")).toHaveCount(0);
    await button(ofCaio, "Criar negócio").first().click();
    await sheet.getByRole("searchbox").fill("Bia");
    await sheet.getByRole("button", { name: /^Bia Inventada/ }).click();
    await sheet.getByRole("radio", { name: "Comprar" }).click();
    await sheet.getByRole("button", { name: "Salvar" }).click();
    await expect(ofCaio).toHaveURL(/\/negocios\/[0-9a-f-]{36}$/);
    await expect(heading(ofCaio, buyer.name)).toBeVisible();
    await expect(ofCaio.getByText(askCaptor)).toBeVisible();
    return ofCaio.url().split("/").at(-1)!;
  });

  const open = await test.step("and links another deal to another property", async () => {
    const { id } = await send<Schemas["SavedDealDto"]>(caio, "POST", "/deals", { contact_id: other.id, intent: "buy" });
    await ofCaio.goto(`/negocios/${id}`);
    await button(ofCaio, "Ligar a um imóvel").click();
    await sheet.getByRole("searchbox").fill("Serra");
    await sheet.getByRole("button", { name: new RegExp(`^${hidden.title}`) }).click();
    await expect(sheet).toContainText(askCaptor);
    await expect(sheet).toContainText(`${captor.name} vai acompanhar este negócio:`);
    await sheet.getByRole("button", { name: "Ligar imóvel" }).click();
    await expect(ofCaio.getByText("Imóvel ligado ao negócio.")).toBeVisible();
    await expect(ofCaio.getByText(`${captor.name} pode acompanhar a etapa deste negócio.`)).toBeVisible();
    return id;
  });

  await test.step("only who manages is warned of the request in the deal", async () => {
    const request = await erasureOf(context, owner.id);
    expect((await dealOf(context, sold)).erasure_request_ids).toEqual([request.id]);
    expect(await dealOf(caio, sold)).toMatchObject({
      erasure_request_ids: [],
      is_link_unavailable: false,
      linked_property: { id: house, lacks_owner_in_deal: null },
    });
  });

  await test.step("the colleague closes the deal and is told nothing of the request", async () => {
    await ofCaio.goto(`/negocios/${sold}`);
    await button(ofCaio, /^Fechar negócio/).first().click();
    await expect(sheet).toContainText(askCaptor);
    await sheet.getByLabel("Honorários em %").fill("5");
    await expect(sheet).not.toContainText("pedido para apagar");
    await sheet.getByRole("button", { name: "Fechar negócio" }).click();
    await expect(ofCaio.getByText(/^Negócio fechado\./)).toBeVisible();
    await expect(sheet).toHaveCount(0);

    expect(await get<Erasure[]>(caio, "/erasure-requests")).toEqual([]);
    const answered = await toCaio();
    expect(answered).toContain(title);
    for (const secret of [owner.id, owner.name, owner.whatsapp.slice(-9), street]) expect(answered).not.toContain(secret);
  });

  await test.step("the owner of the agency is asked, and the captor only knows that it waits", async () => {
    expect(await erasureOf(context, owner.id)).toMatchObject({
      waits_for_answer: true,
      can_answer_closing: true,
      closings: [{ deal_id: sold, property_title: title, is_confirmed: false }],
    });
    expect(await erasureOf(bruno, owner.id)).toMatchObject({ waits_for_answer: true, can_answer_closing: false, closings: [] });
  });

  await test.step("and answers that the data stays", async () => {
    const answer = await openQuestion(ofAna, owner);
    await answer.getByRole("radio", { name: /^Sim, guardar até/ }).check();
    await answer.getByRole("button", { name: "Responder", exact: true }).click();
    await expect(ofAna.getByText("Resposta registrada. Os dados ficam guardados.")).toBeVisible();
    expect(await erasureOf(context, owner.id)).toMatchObject({ status: "open", waits_for_answer: false, closings: [{ is_confirmed: true }] });
    expect((await get<Contact>(bruno, `/contacts/${owner.id}`)).name).toBe(owner.name);
  });

  await test.step("the property whose owner asked to be erased does not change sides, and nobody is told why", async () => {
    const asked = await call(bruno, "POST", `/properties/${house}/side-requests`, { belongs_to: "captor" });
    expect(asked.status).toBe(409);
    expect(asked.body).toMatchObject({
      error: { message: "Este imóvel não pode mudar de lado agora. Fale com o titular ou um administrador." },
    });
  });

  await test.step("once the other one is of the captor, the deal of the colleague says only that it is not available", async () => {
    const requests = `/properties/${hiddenHouse}/side-requests`;
    await send(bruno, "POST", requests, { belongs_to: "captor" });
    const [request] = await get<Schemas["PropertySideRequestDto"][]>(context, `/properties/side-requests?property_id=${hiddenHouse}`);
    await send(context, "POST", `${requests}/${request!.id}/accept`);
    expect((await call(caio, "GET", `/properties/${hiddenHouse}/overview`)).status).toBe(404);

    const deal = await dealOf(caio, open);
    expect(deal).toMatchObject({ is_link_unavailable: true, property_title: hidden.title });
    expect(deal.linked_property ?? null).toBeNull();
    for (const secret of [hiddenHouse, captor.name]) expect(JSON.stringify(deal)).not.toContain(secret);
    expect((await dealOf(context, open)).linked_property).toMatchObject({ id: hiddenHouse });

    await ofCaio.goto(`/negocios/${open}`);
    const section = region(ofCaio, "Imóvel e valores");
    await expect(section.getByText(unavailable)).toBeVisible();
    await expect(section).toContainText("Enquanto o link existir, quem capta o imóvel pode acompanhar a etapa deste negócio.");
    await expect(section).toContainText(hidden.title);
    for (const secret of ["IM-0002", captor.name]) await expect(section).not.toContainText(secret);
    await expect(section.getByRole("link")).toHaveCount(0);
  });

  await test.step("and is freed from it", async () => {
    await button(ofCaio, /^Desligar/).click();
    await ofCaio.getByRole("alertdialog").getByRole("button", { name: "Desligar", exact: true }).click();
    await expect(ofCaio.getByText("Imóvel desligado.")).toBeVisible();
    await expect(region(ofCaio, "Imóvel e valores").getByText(unavailable)).toHaveCount(0);
    expect(await dealOf(caio, open)).toMatchObject({ is_link_unavailable: false, property_title: hidden.title });
  });
});

test("the answer No erases who only owned the sold property, and the deal stays", async ({ context, newContext }) => {
  // Of this test alone, to look for it in the whole database.
  const street = `Rua Inventada ${newPhone()}`;
  const { bruno, caio, owner, house, password } = await signUpTeam(context, newContext, street);
  const buyer = await register(caio, "Bia Inventada");
  await askToErase(context, owner.id, password);
  const { id: sold } = await send<Schemas["SavedDealDto"]>(caio, "POST", "/deals", { contact_id: buyer.id, intent: "buy", property_id: house });
  const { version } = await dealOf(caio, sold);
  await send(caio, "POST", `/deals/${sold}/close`, {
    version,
    property_title: title,
    sale_value_cents: 50_000_000,
    fee: { amount_cents: 2_500_000 },
    closed_on: businessDate(),
  });
  const request = await erasureOf(context, owner.id);
  expect(request).toMatchObject({ waits_for_answer: true, closings: [{ deal_id: sold, is_confirmed: false }] });
  endContestTerm(request.id);
  for (const secret of [owner.whatsapp.slice(-9), street]) expect(databaseDump()).toContain(secret);

  await test.step("the owner of the agency answers No, with the password", async () => {
    const page = await context.newPage();
    const answer = await openQuestion(page, owner);
    await answer.getByRole("radio", { name: "Não, seguir com o pedido" }).check();
    await answer.getByLabel("Senha atual", { exact: true }).fill(password);
    await answer.getByRole("button", { name: "Responder e apagar" }).click();
    await expect(page.getByText("Resposta registrada.", { exact: true })).toBeVisible();
    await page.close();
    const answered = await erasureOf(context, owner.id);
    expect(answered.waits_for_answer).toBe(false);
    expect(answered.refused_at).not.toBeNull();
    expect(await erasureOf(bruno, owner.id)).toMatchObject({ waits_for_answer: false, closings: [], refused_at: null });
  });

  await withErasuresApplied(async () => {
    await expect.poll(async () => (await erasureOf(context, owner.id)).status, { timeout: 30_000 }).toBe("applied");
  });

  await test.step("the owner and the property are emptied", async () => {
    expect(await get<Contact>(context, `/contacts/${owner.id}`)).toMatchObject({ name: "Pessoa removida", whatsapp: "", document: null });
    const property = await get<Schemas["PropertyDto"]>(context, `/properties/${house}`);
    expect(property).toMatchObject({ status: "off_market", street: null });
    expect(property.anonymized_at).not.toBeNull();
    const left = databaseDump();
    for (const secret of [owner.whatsapp.slice(-9), street]) expect(left).not.toContain(secret);
  });

  await test.step("and the deal of the colleague stays closed, with its buyer", async () => {
    expect(await dealOf(caio, sold)).toMatchObject({ property_title: title, closed_on: businessDate(), is_link_unavailable: true });
    expect(await get<Contact>(caio, `/contacts/${buyer.id}`)).toMatchObject({ name: buyer.name, whatsapp: buyer.whatsapp });
    const page = await caio.newPage();
    await page.goto(`/negocios/${sold}`);
    await expect(heading(page, buyer.name)).toBeVisible();
    await expect(region(page, "Imóvel e valores")).toContainText(title);
    await expect(region(page, "Imóvel e valores")).toContainText(unavailable);
    // A closed deal is not changed any more.
    await expect(button(page, /^Desligar/)).toHaveCount(0);
    await expect(page.getByRole("main")).not.toContainText(owner.name);
  });
});

test("the captor follows the stage of the deal of a colleague, and reads nothing else of it", async ({ context, newContext }) => {
  const { bruno, caio, seller, members, house } = await signUpTeam(context, newContext, street);
  const buyer = await register(caio, "Rui Secreto Inventado");
  const value_cents = 43_210_987;
  const { id: deal } = await send<Schemas["SavedDealDto"]>(caio, "POST", "/deals", {
    contact_id: buyer.id,
    intent: "buy",
    property_id: house,
    value_cents,
  });
  const [ofAna, ofBruno, ofCaio] = [await context.newPage(), await bruno.newPage(), await caio.newPage()];
  const toBruno = answersTo(ofBruno);
  const [onHome, onRecord] = ["Seus imóveis em negociação", "Negócios de outras pessoas"].map((name) => region(ofBruno, name));
  const today = businessDate().split("-").reverse().join("/");

  /** The first page and the record, each opened again. */
  async function expectStage(stage: string) {
    for (const [path, block] of [["/", onHome!], [`/imoveis/${house}`, onRecord!]] as const) {
      await ofBruno.goto(path);
      if (block === onRecord) await openAll(ofBruno);
      const row = block.getByRole("listitem");
      await expect(row).toHaveCount(1);
      await expect(row).toContainText("Rui I.");
      await expect(row).toContainText(stage);
      await expect(row).toContainText(`desde ${today}`);
      await expect(block).not.toContainText(seller.name);
    }
    await expect(onRecord!.getByRole("link")).toHaveCount(0);
  }

  await test.step("on the first page and in the record, from the start", () => expectStage("Recebida"));

  await test.step("the colleague moves the deal, and the captor reads the new stage", async () => {
    await ofCaio.goto(`/negocios/${deal}`);
    await button(ofCaio, "Mover para").click();
    await ofCaio.getByRole("dialog").getByRole("radio", { name: "Visita", exact: true }).click();
    await ofCaio.getByRole("dialog").getByRole("button", { name: "Mover" }).click();
    await expect(ofCaio.getByText(`Negócio de ${buyer.name} movido para Visita.`)).toBeVisible();
    await expectStage("Visita");
  });

  await test.step("the owner of the agency changes what that stage says to the captor", async () => {
    await ofAna.goto("/configuracoes/funil");
    await button(ofAna, "Alterar etapa do captador em Visita").click();
    const sheet = ofAna.getByRole("dialog", { name: "Etapa para o captador" });
    await sheet.getByRole("radio", { name: "Proposta" }).click();
    await sheet.getByRole("button", { name: "Salvar" }).click();
    await expect(ofAna.getByText("Etapa para o captador alterada.")).toBeVisible();
    await expectStage("Proposta");
    // The board of the colleague keeps its own name.
    const stages = await get<Schemas["StageDto"][]>(caio, "/stages");
    expect(stages.find(({ simple_stage, name }) => name === "Visita" && simple_stage === "proposal")?.id).toBe((await dealOf(caio, deal)).stage_id);
  });

  await test.step("nothing that the captor received tells the contact, the value nor who looks after it", async () => {
    const followed = await get<Schemas["FollowedDealDto"][]>(bruno, `/properties/${house}/followed-deals`);
    expect(followed).toEqual([{ stage: "proposal", since: expect.any(String), customer_name: "Rui I." }]);
    const answered = await toBruno();
    expect(answered).toContain('"Rui I."');
    for (const secret of [deal, buyer.id, buyer.name, "Secreto", buyer.whatsapp.slice(-9), String(value_cents)]) expect(answered).not.toContain(secret);
    expect((await call(bruno, "GET", `/deals/${deal}`)).status).toBe(404);
  });

  await test.step("who is not the captor any more follows nothing", async () => {
    const { version } = await get<Schemas["PropertyDto"]>(context, `/properties/${house}`);
    const member_id = members.find(({ name }) => name === seller.name)!.id;
    await send(context, "PUT", `/properties/${house}/captor`, { member_id, version });
    expect((await call(bruno, "GET", `/properties/${house}/followed-deals`)).status).toBe(403);

    // The page that was open reads again when it is looked at.
    await expect(onRecord!).toBeVisible();
    await ofBruno.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
    await expect(onRecord!).toHaveCount(0);
    await expect(heading(ofBruno, title)).toBeVisible();

    const read = ofBruno.waitForResponse((response) => new URL(response.url()).pathname === "/api/followed-deals");
    await ofBruno.goto("/");
    expect((await (await read).json()).data).toEqual([]);
    await expect(heading(ofBruno, /./)).toBeVisible();
    await expect(onHome!).toHaveCount(0);

    // The new captor already sees this deal, so it is not one of others.
    await ofCaio.goto(`/imoveis/${house}`);
    await expect(region(ofCaio, "Negócios de outras pessoas")).toContainText("Nenhum negócio de outra pessoa com este imóvel.");
  });
});
