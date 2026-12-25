import type { BrowserContext, Page } from "@playwright/test";
import { businessDate } from "../components/shared/business-date";
import { databaseDump, endContestTerm, newCpf, storeAgencyProperty, webUrl, withErasuresApplied } from "./stack";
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
  await joinAccount(ana, caio, "Caio", "broker");
  const workspace = (await get<Schemas["CurrentUserDto"]>(ana, "/me")).workspace!.id;
  const members = await get<Schemas["MemberDto"][]>(ana, "/members?per_page=100");
  const owner = await register(bruno, "Olga Inventada");
  const house = storeAgencyProperty(workspace, 1, {
    belongs_to: "agency",
    captor: members.find(({ name }) => name === captor.name)!.id,
    owner: owner.id,
    title,
    street,
    notes: "Anotação inventada",
  });
  return { bruno, caio, captor, owner, house, password };
}

async function askToErase(by: BrowserContext, contactId: string, current_password: string) {
  const asked = await by.request.post(`${webUrl}/api/contacts/${contactId}/erasure-requests`, {
    headers: { Origin: webUrl, ...(await shownAccount(by)) },
    multipart: { reason: "A pessoa pediu", current_password },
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
  const { bruno, caio, captor, owner, house, password } = await signUpTeam(context, newContext, street);
  const [buyer, other] = [await register(caio, "Bia Inventada"), await register(caio, "Davi Inventado")];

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
    await sheet.getByRole("button", { name: "Salvar" }).click();
    await expect(ofCaio).toHaveURL(/\/negocios\/[0-9a-f-]{36}$/);
    await expect(heading(ofCaio, buyer.name)).toBeVisible();
    await expect(ofCaio.getByText(askCaptor)).toBeVisible();
    return ofCaio.url().split("/").at(-1)!;
  });

  const open = await test.step("and links another deal to it", async () => {
    const { id } = await send<Schemas["SavedDealDto"]>(caio, "POST", "/deals", { contact_id: other.id, intent: "buy" });
    await ofCaio.goto(`/negocios/${id}`);
    await button(ofCaio, "Ligar a um imóvel").click();
    await sheet.getByRole("searchbox").fill("Lago");
    await sheet.getByRole("button", { name: new RegExp(`^${title}`) }).click();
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

  await test.step("once the property is of the captor, the deals of the colleague say only that it is not available", async () => {
    await send(bruno, "POST", `/properties/${house}/side-requests`, { belongs_to: "captor" });
    const [request] = await get<Schemas["PropertySideRequestDto"][]>(context, `/properties/side-requests?property_id=${house}`);
    await send(context, "POST", `/properties/${house}/side-requests/${request!.id}/accept`);
    expect((await call(caio, "GET", `/properties/${house}/overview`)).status).toBe(404);

    for (const id of [open, sold]) {
      const deal = await dealOf(caio, id);
      expect(deal).toMatchObject({ is_link_unavailable: true, property_title: title });
      expect(deal.linked_property ?? null).toBeNull();
      expect(JSON.stringify(deal)).not.toContain(house);
      expect((await dealOf(context, id)).linked_property).toMatchObject({ id: house });

      await ofCaio.goto(`/negocios/${id}`);
      const section = region(ofCaio, "Imóvel e valores");
      await expect(section.getByText(unavailable)).toBeVisible();
      await expect(section).toContainText(title);
      await expect(section).not.toContainText("IM-0001");
      await expect(section.getByRole("link")).toHaveCount(0);
    }
    // The closed one, still on the page, is not changed any more.
    await expect(button(ofCaio, /^Desligar/)).toHaveCount(0);
  });

  await test.step("and the open one is freed from it", async () => {
    await ofCaio.goto(`/negocios/${open}`);
    await button(ofCaio, /^Desligar/).click();
    await ofCaio.getByRole("alertdialog").getByRole("button", { name: "Desligar", exact: true }).click();
    await expect(ofCaio.getByText("Imóvel desligado.")).toBeVisible();
    await expect(region(ofCaio, "Imóvel e valores").getByText(unavailable)).toHaveCount(0);
    expect(await dealOf(caio, open)).toMatchObject({ is_link_unavailable: false, property_title: title });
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
    await expect(page.getByRole("main")).not.toContainText(owner.name);
  });
});
