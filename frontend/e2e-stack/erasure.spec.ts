import type { BrowserContext, Page } from "@playwright/test";
import { endContestTerm, newCpf, webUrl, withErasuresApplied } from "./stack";
import {
  address,
  button,
  call,
  expect,
  get,
  heading,
  joinAccount,
  newPhone,
  send,
  shownAccount,
  signUpAgency,
  test,
  type Schemas,
} from "./test";

type Contact = Schemas["ContactDto"];
type Deal = Schemas["DealDto"];
type Erasure = Schemas["ErasureDto"];
type Failure = Schemas["ErrorBody"];

test.describe.configure({ timeout: 180_000 });

const today = new Intl.DateTimeFormat("en-CA", { timeZone: "America/Sao_Paulo" }).format(new Date());
const question = /^Este pedido espera a sua resposta/;

/** What the API says of the question to who can answer it, as anybody else has to receive it. */
const untold = {
  can_answer_closing: false,
  closings: [],
  waiting_since: null,
  kept_anyway_until: null,
  is_late: false,
  refused_at: null,
  refused_by_id: null,
};

async function register(broker: BrowserContext, name: string) {
  const data = {
    name,
    whatsapp: newPhone(),
    email: "cliente@example.com",
    ownership: "me",
    document: { type: "cpf", value: newCpf() },
    rg: "1234567",
    ...address,
  };
  const { id } = await send<Contact>(broker, "POST", "/contacts", data);
  return { id, name, whatsapp: data.whatsapp };
}

const openDeal = async (broker: BrowserContext, contact_id: string, property_title: string) =>
  (await send<{ id: string }>(broker, "POST", "/deals", { contact_id, intent: "buy", property_title })).id;

async function close(broker: BrowserContext, dealId: string) {
  const { version, property_title } = await get<Deal>(broker, `/deals/${dealId}`);
  await send(broker, "POST", `/deals/${dealId}/close`, {
    version,
    property_title,
    sale_value_cents: 35_000_000,
    fee: { amount_cents: 910_000 },
    closed_on: today,
  });
}

async function askToErase(owner: BrowserContext, contactId: string, current_password: string) {
  const response = await owner.request.post(`${webUrl}/api/contacts/${contactId}/erasure-requests`, {
    headers: { Origin: webUrl, ...(await shownAccount(owner)) },
    multipart: { reason: "A pessoa pediu", current_password },
  });
  expect(response.status(), await response.text()).toBe(201);
}

async function erasureOf(reader: BrowserContext, contactId: string) {
  const found = await get<Erasure[]>(reader, `/erasure-requests?contact_id=${contactId}`);
  expect(found).toHaveLength(1);
  return found[0];
}

const answer = (reader: BrowserContext, requestId: string, body: Schemas["AnswerClosingBody"]) =>
  call<Failure>(reader, "POST", `/erasure-requests/${requestId}/closing-answer`, body);

const homeBlock = (page: Page) => page.getByRole("region", { name: /^Pedidos para apagar dados/ });

async function openQuestion(page: Page, customer: { id: string; name: string }) {
  await page.goto("/");
  const row = homeBlock(page).getByRole("listitem").filter({ hasText: customer.name });
  await row.getByRole("link", { name: /^Responder/ }).click();
  await expect(page).toHaveURL(`${webUrl}/clientes/${customer.id}`);
  await expect(heading(page, question, 3)).toBeVisible();
  await expect(page.getByText(/^Um negócio foi fechado com o cliente depois do pedido\./)).toBeVisible();
  await button(page, "Responder").click();
  return page.getByRole("dialog", { name: "Responder sobre o negócio fechado" });
}

test("a deal closed after the request to erase waits for the owner, who keeps the data or lets it go", async ({ context, newContext }) => {
  const owner = await signUpAgency(context, "Ana");
  const [broker, colleague] = [await newContext(), await newContext()];
  const { password: brokerPassword } = await joinAccount(context, broker, "Bruno", "broker");
  await joinAccount(context, colleague, "Caio", "broker");

  const silent = await register(broker, "Sílvio Inventado");
  const kept = await register(broker, "Guida Inventada");
  const erased = await register(broker, "Apolo Inventado");
  const customers = [silent, kept, erased];
  const deals = new Map<string, string>();
  for (const { id, name } of customers) deals.set(id, await openDeal(broker, id, `Casa de ${name}`));

  const page = await context.newPage();
  await test.step("the owner asks to erase, by the record or by the API", async () => {
    await askToErase(context, silent.id, owner.password);
    await askToErase(context, kept.id, owner.password);
    await page.goto(`/clientes/${erased.id}`);
    await button(page, /^Pedir para apagar/).click();
    const sheet = page.getByRole("dialog", { name: "Pedir para apagar dados" });
    await sheet.getByLabel("Motivo").fill("A pessoa pediu");
    await sheet.getByLabel("Senha atual", { exact: true }).fill(owner.password);
    await sheet.getByRole("button", { name: "Enviar pedido" }).click();
    await expect(page.getByText("Pedido enviado. Nada foi apagado ainda.")).toBeVisible();
    await expect(heading(page, question, 3)).toHaveCount(0);
  });

  for (const { id } of customers) await close(broker, deals.get(id)!);
  const requests = await Promise.all(customers.map(({ id }) => erasureOf(context, id)));
  const [ofSilent, ofKept, ofErased] = requests;

  await test.step("the owner is asked about each closing, and nobody else is told of the question", async () => {
    for (const { id } of requests) endContestTerm(id);
    for (const { id, name } of customers) {
      const seen = await erasureOf(context, id);
      expect(seen).toMatchObject({ status: "open", waits_for_answer: true, can_answer_closing: true, is_late: true });
      expect(seen.waiting_since).not.toBeNull();
      expect(seen.closings).toMatchObject([{ deal_id: deals.get(id), property_title: `Casa de ${name}`, is_confirmed: false }]);
      expect(await erasureOf(broker, id)).toMatchObject({ ...untold, waits_for_answer: true });
    }
    expect(await get<Erasure[]>(colleague, "/erasure-requests")).toEqual([]);
    expect(await get<Erasure[]>(broker, "/erasure-requests?answerable=true")).toEqual([]);
  });

  await test.step("the broker of the request cannot answer, and the page does not offer it", async () => {
    for (const { id, closings } of requests) {
      const closing_ids = closings.map(({ closing_id }) => closing_id);
      for (const body of [
        { keeps_data: true, closing_ids },
        { keeps_data: false, closing_ids, current_password: brokerPassword },
      ]) {
        const refused = await answer(broker, id, body);
        expect([refused.status, refused.body.error.code]).toEqual([403, "forbidden"]);
        expect((await answer(colleague, id, body)).status).toBe(403);
      }
    }
    const own = await broker.newPage();
    const read = own.waitForResponse((response) => response.url().includes("/api/erasure-requests?"));
    await own.goto("/");
    expect((await read).status()).toBe(200);
    await own.waitForLoadState("networkidle");
    await expect(homeBlock(own)).toHaveCount(0);
    await own.goto(`/clientes/${kept.id}`);
    await expect(own.getByText("O pedido espera uma decisão da conta. Até lá, nada é apagado.")).toBeVisible();
    await expect(heading(own, question, 3)).toHaveCount(0);
    await expect(button(own, "Responder")).toHaveCount(0);
  });

  await test.step("the owner answers yes for one", async () => {
    const sheet = await openQuestion(page, kept);
    await expect(sheet.getByRole("link", { name: `Casa de ${kept.name}` })).toBeVisible();
    await sheet.getByRole("radio", { name: /^Sim, guardar até/ }).check();
    await expect(sheet.getByLabel("Senha atual", { exact: true })).toHaveCount(0);
    await sheet.getByRole("button", { name: "Responder", exact: true }).click();
    await expect(page.getByText("Resposta registrada. Os dados ficam guardados.")).toBeVisible();
    // The hourly routine has not run yet.
    const retained_until = ofKept.closings[0].keeps_until;
    const seen = await erasureOf(context, kept.id);
    expect(seen).toMatchObject({ status: "open", waits_for_answer: false, retained_until, closings: [{ is_confirmed: true }] });
    expect(await erasureOf(broker, kept.id)).toMatchObject({ waits_for_answer: false, retained_until });
    await expect(page.getByText(/^Um negócio fechado guarda estes dados\./)).toBeVisible();
    await expect(page.getByText(/apagados em breve/)).toHaveCount(0);
  });

  await test.step("and no for the other, only with the right password", async () => {
    const closing_ids = ofErased.closings.map(({ closing_id }) => closing_id);
    const wrong = await answer(context, ofErased.id, { keeps_data: false, closing_ids, current_password: "Senha-errada-1!" });
    expect([wrong.status, wrong.body.error.field]).toEqual([422, "current_password"]);
    const sheet = await openQuestion(page, erased);
    await sheet.getByRole("radio", { name: "Não, seguir com o pedido" }).check();
    await sheet.getByLabel("Senha atual", { exact: true }).fill(owner.password);
    await sheet.getByRole("button", { name: "Responder e apagar" }).click();
    await expect(page.getByText("Resposta registrada.", { exact: true })).toBeVisible();
    const seen = await erasureOf(context, erased.id);
    expect(seen.waits_for_answer).toBe(false);
    expect(seen.refused_at).not.toBeNull();
    expect(await erasureOf(broker, erased.id)).toMatchObject(untold);
  });

  await withErasuresApplied(async () => {
    const status = async () => (await erasureOf(context, erased.id)).status;
    await expect.poll(status, { timeout: 30_000 }).toBe("applied");
  });

  await test.step("only the customer of the no was erased", async () => {
    expect(await get<Contact>(context, `/contacts/${erased.id}`)).toMatchObject({
      name: "Pessoa removida",
      whatsapp: "",
      email: null,
      document: null,
      rg: null,
      zip_code: null,
      street: null,
      anonymized_on: today,
    });
    expect(await get<Contact[]>(context, `/contacts?text=${erased.whatsapp}`)).toEqual([]);
    expect(await get<Deal>(context, `/deals/${deals.get(erased.id)}`)).toMatchObject({ property_title: `Casa de ${erased.name}` });
    for (const { id, name, whatsapp } of [silent, kept]) {
      expect(await get<Contact>(broker, `/contacts/${id}`)).toMatchObject({
        name,
        email: "cliente@example.com",
        rg: { ending: "67" },
        street: address.street,
      });
      expect(await get<Contact[]>(context, `/contacts?text=${whatsapp}`)).toHaveLength(1);
    }
    expect(await erasureOf(context, silent.id)).toMatchObject({ id: ofSilent.id, status: "open", waits_for_answer: true });
    const { keeps_until } = ofKept.closings[0];
    for (const reader of [context, broker]) {
      expect(await erasureOf(reader, kept.id)).toMatchObject({ id: ofKept.id, status: "open", retained_until: keeps_until });
    }
    await page.goto(`/clientes/${kept.id}`);
    await expect(page.getByText(/^Um negócio fechado guarda estes dados\./)).toBeVisible();
  });

  await test.step("another closing asks again, and the broker does not learn what already keeps the data", async () => {
    const other = await openDeal(broker, kept.id, "Outra casa");
    await close(broker, other);
    const seen = await erasureOf(context, kept.id);
    expect(seen).toMatchObject({ waits_for_answer: true, can_answer_closing: true });
    expect(seen.kept_anyway_until).toBe(ofKept.closings[0].keeps_until);
    expect(await erasureOf(broker, kept.id)).toMatchObject({ ...untold, waits_for_answer: true });
  });
});

test("an admin who brought the customer is only the broker of the request, and cannot answer it", async ({ context, newContext }) => {
  const owner = await signUpAgency(context, "Ana");
  const admin = await newContext();
  const { password } = await joinAccount(context, admin, "Davi", "admin");
  const customer = await register(admin, "Guida Inventada");
  const deal = await openDeal(admin, customer.id, "Casa do Davi");
  await askToErase(context, customer.id, owner.password);
  await close(admin, deal);

  const asked = await erasureOf(context, customer.id);
  expect(asked).toMatchObject({ waits_for_answer: true, can_answer_closing: true, closings: [{ is_confirmed: false }] });
  endContestTerm(asked.id);
  expect(await erasureOf(admin, customer.id)).toMatchObject({ ...untold, waits_for_answer: true });
  expect(await get<Erasure[]>(admin, "/erasure-requests?answerable=true")).toEqual([]);

  const closing_ids = asked.closings.map(({ closing_id }) => closing_id);
  for (const body of [
    { keeps_data: true, closing_ids },
    { keeps_data: false, closing_ids, current_password: password },
  ]) {
    const refused = await answer(admin, asked.id, body);
    expect([refused.status, refused.body.error.code]).toEqual([403, "forbidden"]);
  }
  const page = await admin.newPage();
  await page.goto(`/clientes/${customer.id}`);
  await expect(page.getByText("O pedido espera uma decisão da conta. Até lá, nada é apagado.")).toBeVisible();
  await expect(button(page, "Responder")).toHaveCount(0);
  expect(await erasureOf(context, customer.id)).toMatchObject({ waits_for_answer: true, can_answer_closing: true });
});
