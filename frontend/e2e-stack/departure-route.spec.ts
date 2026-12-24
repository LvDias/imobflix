import type { BrowserContext, Page } from "@playwright/test";
import { authenticator, newCpf, takeMail, webUrl, withErasuresApplied } from "./stack";
import {
  address,
  button,
  call,
  expect,
  get,
  heading,
  joinAccount,
  newPhone,
  region,
  send,
  signUpAgency,
  signUpOwner,
  test,
  type Person,
  type Schemas,
} from "./test";

type Contact = Schemas["ContactDto"];
type Deal = Schemas["DealDto"];
type Failure = Schemas["ErrorBody"];
type Settled = Schemas["SettledDealDto"];
type Customer = { id: string; name: string; cpf: string; whatsapp: string };

test.describe.configure({ timeout: 240_000 });
// The stack starts with both off, as the site does: export them before `make e2e-stack-up` and before the tests.
const switches = ["DEPARTURES_ENABLED", "DEPARTURE_PACKAGES_ENABLED"];
test.skip(switches.some((name) => process.env[name] !== "true"), `needs ${switches.join(" and ")}`);

const today = new Intl.DateTimeFormat("en-CA", { timeZone: "America/Sao_Paulo" }).format(new Date());

async function register(broker: BrowserContext, name: string): Promise<Customer> {
  const cpf = newCpf();
  const whatsapp = newPhone();
  const { id } = await send<Contact>(broker, "POST", "/contacts", {
    name,
    whatsapp,
    email: "cliente@example.com",
    ownership: "me",
    document: { type: "cpf", value: cpf },
    rg: "1234567",
    ...address,
  });
  return { id, name, cpf, whatsapp };
}

const openDeal = async (context: BrowserContext, contact_id: string, property_title: string) =>
  (await send<{ id: string }>(context, "POST", "/deals", { contact_id, intent: "buy", property_title })).id;

/** A proposal keeps the deal, and its customer, in the agency when the broker leaves. */
async function openHeld(broker: BrowserContext, contact_id: string, property_title: string) {
  const deal_id = await openDeal(broker, contact_id, property_title);
  const occurred_at = new Date().toISOString();
  await send(broker, "POST", "/activities", { deal_id, kind: "proposal", occurred_at, text: "Proposta inventada" });
  return deal_id;
}

const memberId = async (owner: BrowserContext, name: string) =>
  (await get<Schemas["MemberDto"][]>(owner, "/members?per_page=100")).find((member) => member.name === name)!.id;

const start = (context: BrowserContext, body: Schemas["StartDepartureBody"]) =>
  call<{ data: { id: string } } & Failure>(context, "POST", "/member-departures/start", body);

/** The broker leaves by the API, as the page does. */
async function leave(broker: BrowserContext, { password }: Person) {
  const { version } = await get<Schemas["DeparturePreviewDto"]>(broker, "/departure-preview");
  const { status, body } = await start(broker, { version, current_password: password });
  expect(status, JSON.stringify(body)).toBe(201);
  return body.data.id;
}

const release = async (owner: BrowserContext, dealId: string) => {
  const { version, hold } = await get<Deal>(owner, `/deals/${dealId}`);
  await send(owner, "POST", `/deals/${dealId}/release`, {
    version,
    confirms_customer_leaves: hold!.customer_leaves,
    confirms_deal_leaves: hold!.deal_leaves,
  });
};

const settled = async (reader: BrowserContext, path: string, dealId: string) => {
  const { status, body } = await call<{ deals: Settled[] }>(reader, "GET", path);
  expect(status).toBe(200);
  return body.deals.find(({ deal_id }) => deal_id === dealId)!;
};

const loadedAt = (page: Page) => page.evaluate(() => performance.timeOrigin);

/** What the browser asked, which has to be nothing, and when the document of now was loaded. */
async function watchBrowser(page: Page) {
  const questions: string[] = [];
  page.on("dialog", (dialog) => {
    questions.push(dialog.type());
    void dialog.dismiss();
  });
  const before = await loadedAt(page);
  return {
    questions,
    isReplaced: () => expect.poll(() => loadedAt(page).catch(() => before), { timeout: 15_000 }).not.toBe(before),
  };
}

async function typeDescription(page: Page) {
  await region(page, "Descrição").getByRole("button", { name: "Adicionar" }).click();
  await page.getByLabel("Descrição").last().click();
  await page.keyboard.type("Texto que ainda não foi salvo");
}

async function turnOnTwoSteps(context: BrowserContext, { password }: Person) {
  const { secret } = await send<Schemas["TwoFactorSetupDto"]>(context, "POST", "/two-factor", { current_password: password });
  const nextCode = authenticator(secret);
  await send(context, "POST", "/two-factor/confirm", { code: await nextCode() });
  return nextCode;
}

/** Confirms with a wrong password, without the code, with a wrong code and at last with everything right. */
async function confirmWithBoth(page: Page, opener: string, submit: string, { password }: Person, nextCode: () => Promise<string>) {
  const answers: number[] = [];
  page.on("response", (response) => {
    if (response.url().endsWith("/member-departures/start")) answers.push(response.status());
  });
  await button(page, opener).click();
  const sheet = page.getByRole("dialog", { name: `${opener === submit ? "Sair de" : "Remover"} ` });
  const typed = sheet.getByLabel("Senha atual", { exact: true });
  const go = sheet.getByRole("button", { name: submit, exact: true });
  await typed.fill("Senha-errada-1!");
  await go.click();
  await expect(typed).toHaveAccessibleDescription(/senha/i);
  await expect(typed).toHaveValue("");
  await typed.fill(password);
  await go.click();
  const code = sheet.getByLabel("Código do aplicativo");
  await expect(code).toBeVisible();
  const right = await nextCode();
  await typed.fill(password);
  await code.fill(right === "000000" ? "000001" : "000000");
  await go.click();
  await expect(code).toHaveValue("");
  expect(answers).toEqual([422, 422, 422]);
  await typed.fill(password);
  await code.fill(right);
  await go.click();
  return answers;
}

test("a broker leaves by the page, with the password and the second step, and nothing of the account stays open", async ({
  context,
  newContext,
}) => {
  const owner = await signUpAgency(context, "Ana");
  const broker = await newContext();
  const bruno = await joinAccount(context, broker, "Bruno", "broker");
  const goes = await register(broker, "Bia Inventada");
  const deal = await openDeal(broker, goes.id, "Casa da Bia");
  const nextCode = await turnOnTwoSteps(broker, bruno);

  const tab = await broker.newPage();
  await tab.goto(`/negocios/${deal}`);
  await typeDescription(tab);
  const other = await watchBrowser(tab);
  const page = await broker.newPage();
  await page.goto("/configuracoes/membros/sair");
  const here = await watchBrowser(page);
  await confirmWithBoth(page, "Sair da imobiliária", "Sair da imobiliária", bruno, nextCode);

  await test.step("the page becomes the record of the departure, and the browser asks nothing", async () => {
    await expect(page).toHaveURL(/\/configuracoes\/seguranca\/saidas\/[\da-f-]{36}$/);
    await expect(heading(page, `Sua saída de ${owner.account}`)).toBeVisible();
    await expect(page.getByText(`Você saiu de ${owner.account}.`)).toBeVisible();
    await here.isReplaced();
    await other.isReplaced();
    await expect(async () => expect(await tab.content()).not.toContain(goes.name)).toPass();
    expect([...here.questions, ...other.questions]).toEqual([]);
  });

  await test.step("who left opens nothing of the agency, and the agency no longer has the customer", async () => {
    expect((await get<Schemas["CurrentUserDto"]>(broker, "/me")).workspace).toBeNull();
    for (const path of [`/contacts/${goes.id}`, `/deals/${deal}`, "/members", "/departure-preview"]) {
      expect((await call(broker, "GET", path)).status, path).toBeGreaterThanOrEqual(400);
    }
    expect((await call(context, "GET", `/contacts/${goes.id}`)).status).toBe(404);
    const members = await get<Schemas["MemberDto"][]>(context, "/members?per_page=100");
    expect(members.map(({ name }) => name)).toEqual([owner.name]);
  });

  await test.step("both are told, without the name of a customer", async () => {
    const mails = [
      await takeMail(bruno.email, "Você saiu de uma imobiliária no Imobflix"),
      await takeMail(owner.email, "Uma pessoa saiu da sua imobiliária no Imobflix"),
    ];
    for (const mail of mails) {
      expect(mail).toContain(owner.account);
      expect(mail).not.toContain("Bia");
    }
  });
});

test("the owner removes a broker by the page, with the password and the second step", async ({ context, newContext }) => {
  const owner = await signUpAgency(context, "Ana");
  const [removed, colleague] = [await newContext(), await newContext()];
  const caio = await joinAccount(context, removed, "Caio", "broker");
  const davi = await joinAccount(context, colleague, "Davi", "broker");
  const customer = await register(removed, "Cora Inventada");
  await openDeal(removed, customer.id, "Casa da Cora");
  const [ownerId, caioId] = [await memberId(context, owner.name), await memberId(context, caio.name)];

  await test.step("a colleague removes nobody, and the owner does not leave", async () => {
    const { version } = await get<Schemas["DeparturePreviewDto"]>(context, `/departure-preview?member_id=${caioId}`);
    for (const [who, password, member_id] of [
      [colleague, davi.password, caioId],
      [removed, caio.password, ownerId],
      [context, owner.password, null],
      [context, owner.password, ownerId],
    ] as const) {
      expect((await start(who, { version, current_password: password, member_id })).status).toBe(403);
    }
  });

  await test.step("what changed after the page was read is shown before anything is done", async () => {
    const { version } = await get<Schemas["DeparturePreviewDto"]>(context, `/departure-preview?member_id=${caioId}`);
    await openDeal(removed, customer.id, "Sala da Cora");
    const { status, body } = await start(context, { version, current_password: owner.password, member_id: caioId });
    expect([status, body.error.code]).toEqual([409, "conflict"]);
    expect((await call(removed, "GET", `/contacts/${customer.id}`)).status).toBe(200);
  });

  const nextCode = await turnOnTwoSteps(context, owner);
  const page = await context.newPage();
  await page.goto(`/configuracoes/membros/${caioId}/remover`);
  const here = await watchBrowser(page);
  await confirmWithBoth(page, `Remover ${caio.name}`, "Remover", owner, nextCode);
  await expect(page).toHaveURL(/\/configuracoes\/membros\/saidas\/[\da-f-]{36}$/);
  await expect(heading(page, `Saída de ${caio.name}`)).toBeVisible();
  await expect(page.getByText(`${caio.name} não faz mais parte da imobiliária.`)).toBeVisible();
  await expect(page.getByText(`Removido por ${owner.name}.`, { exact: false })).toBeVisible();
  await here.isReplaced();
  expect(here.questions).toEqual([]);

  const own = await removed.newPage();
  await own.goto(`/configuracoes/seguranca/saidas/${page.url().split("/").at(-1)}`);
  await expect(own.getByText(/^A imobiliária encerrou a sua participação em/)).toBeVisible();
  expect((await call(removed, "GET", `/contacts/${customer.id}`)).status).toBeGreaterThanOrEqual(400);
  await takeMail(caio.email, "Sua participação em uma imobiliária terminou");
});

test("a held deal has its commission and its contest answered, and ends closed, lost or released", async ({
  context,
  newContext,
}) => {
  await signUpAgency(context, "Ana");
  const broker = await newContext();
  const bruno = await joinAccount(context, broker, "Bruno", "broker");
  const [closed, lost, released, refused] = [
    await register(broker, "Fábio Inventado"),
    await register(broker, "Paula Inventada"),
    await register(broker, "Lia Inventada"),
    await register(broker, "Rui Inventado"),
  ];
  const sale = await openHeld(broker, closed.id, "Casa do Fábio");
  const loss = await openHeld(broker, lost.id, "Casa da Paula");
  const freed = await openHeld(broker, released.id, "Casa da Lia");
  const before = await openHeld(broker, refused.id, "Casa do Rui");
  await send(context, "POST", `/deals/${before}/lose`, {
    version: (await get<Deal>(context, `/deals/${before}`)).version,
    reason: "gave_up",
  });
  const departure = await leave(broker, bruno);
  const [theirs, ours] = [`/departures/${departure}`, `/member-departures/${departure}`];

  const own = await broker.newPage();
  await own.goto(`/configuracoes/seguranca/saidas/${departure}`);
  const agency = await context.newPage();
  await agency.goto(`/configuracoes/membros/saidas/${departure}`);
  await expect(region(agency, "Negócios retidos").getByRole("listitem")).toHaveCount(3);

  const record = async (opener: string, option: string, field: string, value: string) => {
    await button(agency, `${opener}: ${closed.name}`).click();
    const sheet = agency.getByRole("dialog", { name: opener });
    await sheet.getByRole("radio", { name: option, exact: true }).click();
    await sheet.getByLabel(field, { exact: true }).fill(value);
    await sheet.getByRole("button", { name: "Salvar" }).click();
    await expect(sheet).toHaveCount(0);
  };
  const answer = async (label: string) => {
    await own.reload();
    await button(own, new RegExp(`^${label}: comissão de Fábio`)).click();
    await own.getByRole("alertdialog").getByRole("button", { name: label }).click();
  };

  await test.step("a commission is recorded, refused, recorded again and accepted", async () => {
    await record("Registrar comissão", "Valor", "Valor em reais", "1000,00");
    await answer("Não concordo");
    await expect(own.getByText(/^Você não concordou em/)).toBeVisible();
    expect((await settled(context, ours, sale)).commission).toMatchObject({ value: { amount_cents: 100_000 }, answer: "disagreed" });
    await agency.reload();
    await record("Alterar comissão", "Porcentagem dos honorários", "Porcentagem", "40");
    await answer("Aceitar");
    await expect(own.getByText(/^Você aceitou em/)).toBeVisible();
    expect((await settled(context, ours, sale)).commission).toMatchObject({ value: { percentage: "40.0000" }, answer: "accepted" });
    await agency.reload();
    await expect(button(agency, `Alterar comissão: ${closed.name}`)).toHaveCount(0);
  });

  await test.step("a hold is contested and kept, and a deal lost before the departure has its commission refused", async () => {
    await button(own, /^Contestar a retenção: Lia/).click();
    let sheet = own.getByRole("dialog");
    await sheet.getByLabel("Motivo").fill("A proposta foi recusada");
    await sheet.getByRole("button", { name: "Enviar contestação" }).click();
    await expect(sheet).toHaveCount(0);
    await button(own, /^Contestar e pedir comissão:/).click();
    sheet = own.getByRole("dialog");
    await sheet.getByLabel("Motivo").fill("O cliente ainda queria");
    await sheet.getByRole("radio", { name: "Valor", exact: true }).click();
    await sheet.getByLabel("Valor em reais").fill("500,00");
    await sheet.getByRole("button", { name: "Enviar contestação" }).click();
    await expect(sheet).toHaveCount(0);

    await agency.reload();
    await expect(agency.getByText("A proposta foi recusada")).toBeVisible();
    for (const label of ["Manter retido", "Recusar"]) {
      await button(agency, new RegExp(`^${label}: `)).click();
      await agency.getByRole("alertdialog").getByRole("button", { name: label }).click();
      await expect(button(agency, new RegExp(`^${label}: `))).toHaveCount(0);
    }
    await own.reload();
    await expect(own.getByText(/^A imobiliária manteve a retenção em/)).toBeVisible();
    await expect(own.getByText(/^A imobiliária recusou em/)).toBeVisible();
  });

  await test.step("closing takes the customer and never the deal, and has to be confirmed", async () => {
    const { version, property_title } = await get<Deal>(context, `/deals/${sale}`);
    const body = {
      version,
      property_title,
      sale_value_cents: 35_000_000,
      fee: { amount_cents: 910_000 },
      closed_on: today,
    };
    const unconfirmed = await call<Failure>(context, "POST", `/deals/${sale}/close`, body);
    expect([unconfirmed.status, unconfirmed.body.error.field]).toEqual([422, "confirms_customer_leaves"]);
    await send(context, "POST", `/deals/${sale}/close`, { ...body, confirms_customer_leaves: true });
    expect((await call(context, "GET", `/contacts/${closed.id}`)).status).toBe(404);
    expect((await call(context, "GET", `/deals/${sale}`)).status).toBe(200);
  });

  await test.step("losing and releasing take the page away without a question of the browser", async () => {
    const page = await context.newPage();
    await page.goto(`/negocios/${loss}`);
    await button(page, "Mover para").click();
    const sheet = page.getByRole("dialog");
    await sheet.getByRole("radio", { name: "Perdido" }).click();
    await sheet.getByRole("button", { name: "Mover" }).click();
    await sheet.getByRole("radio", { name: "Outro" }).click();
    await sheet.getByRole("textbox").fill("Motivo inventado");
    const losing = await watchBrowser(page);
    await sheet.getByRole("button", { name: "Marcar como perdido" }).click();
    await losing.isReplaced();

    const reader = await context.newPage();
    await reader.goto(`/negocios/${freed}`);
    await expect(heading(reader, released.name)).toBeVisible();
    await typeDescription(reader);
    const reading = await watchBrowser(reader);
    await page.goto(`/negocios/${freed}`);
    const releasing = await watchBrowser(page);
    await button(page, /^Liberar/).click();
    await page.getByRole("alertdialog", { name: /^Liberar o negócio/ }).getByRole("button", { name: "Liberar" }).click();
    await releasing.isReplaced();
    await reading.isReplaced();
    await expect(page).toHaveURL(`${webUrl}/negocios`);
    for (const shown of [page, reader]) {
      await expect(async () => expect(await shown.content()).not.toContain(released.name)).toPass();
    }
    expect([...losing.questions, ...releasing.questions, ...reading.questions]).toEqual([]);
    for (const path of [`/deals/${loss}`, `/deals/${freed}`, `/contacts/${lost.id}`, `/contacts/${released.id}`]) {
      expect((await call(context, "GET", path)).status, path).toBe(404);
    }
  });

  await test.step("who left reads how each hold ended, never why nor by whom", async () => {
    const states = await Promise.all([sale, loss, freed].map(async (id) => (await settled(broker, theirs, id)).hold?.state));
    expect(states).toEqual(["closed", "returned", "returned"]);
    await own.reload();
    await expect(own.getByRole("main")).not.toContainText(/Motivo inventado|Ana Exemplo/);
    const { status } = await call(broker, "POST", `${theirs}/deals/${loss}/contest`, { reason: "Tarde demais" });
    expect(status).toBe(409);
  });
});

test("who left reads the page without an account, and the customers arrive in the individual one", async ({ context, newContext }) => {
  const owner = await signUpAgency(context, "Ana");
  const broker = await newContext();
  const bruno = await joinAccount(context, broker, "Bruno", "broker");
  const goes = await register(broker, "Bia Inventada");
  const held = await register(broker, "Hugo Inventado");
  await openDeal(broker, goes.id, "Casa da Bia");
  const waiting = await openHeld(broker, held.id, "Casa do Hugo");
  await openDeal(broker, held.id, "Sala do Hugo");
  const departure = await leave(broker, bruno);

  const page = await broker.newPage();
  await test.step("without an account, the page of the departure opens and the e-mail says who waits", async () => {
    await withErasuresApplied(async () => {
      expect(await takeMail(bruno.email, "Clientes esperam por você no Imobflix")).toContain("1 cliente que você trouxe espera");
    });
    await page.goto(`/configuracoes/seguranca/saidas/${departure}`);
    await expect(heading(page, `Sua saída de ${owner.account}`)).toBeVisible();
    await expect(region(page, "Negócios retidos").getByText("Em andamento")).toBeVisible();
    expect((await get<Schemas["CurrentUserDto"]>(broker, "/me")).workspace).toBeNull();
  });

  const customers = async () => (await get<Contact[]>(broker, "/contacts?per_page=100")).map(({ id, name }) => ({ id, name }));
  await send(broker, "POST", "/workspaces", { name: bruno.account, document_type: "cpf", document: bruno.cpf });
  await withErasuresApplied(() => expect.poll(async () => (await customers()).map(({ name }) => name), { timeout: 40_000 }).toEqual([goes.name]));

  await test.step("who arrived is whole, under an id of the new account", async () => {
    const [{ id }] = await customers();
    expect(id).not.toBe(goes.id);
    expect(await get<Contact>(broker, `/contacts/${id}`)).toMatchObject({ name: goes.name, rg: { ending: "67" } });
    expect((await get<Schemas["ArrivalDto"]>(broker, `/contacts/${id}/arrival`)).missing_files).toEqual([]);
    const deals = await get<{ property_title: string }[]>(broker, `/deals?contact_id=${id}`);
    expect(deals.map(({ property_title }) => property_title)).toEqual(["Casa da Bia"]);
    await page.goto(`/clientes/${id}`);
    await expect(heading(page, goes.name)).toBeVisible();
  });

  await test.step("the held one arrives only after the release", async () => {
    await release(context, waiting);
    await withErasuresApplied(() =>
      expect.poll(async () => (await customers()).map(({ name }) => name).sort(), { timeout: 40_000 }).toEqual([goes.name, held.name]),
    );
    await page.goto(`/configuracoes/seguranca/saidas/${departure}`);
    await expect(heading(page, `Sua saída de ${owner.account}`)).toBeVisible();
  });
});

async function recordByThePage(page: Page, broker: BrowserContext, departure: string, customer: Customer) {
  await page.goto(`/configuracoes/seguranca/saidas/${departure}`);
  const search = region(page, "Registrar pedido de um cliente");
  await search.getByLabel("CPF, CNPJ ou WhatsApp inteiro").fill(customer.cpf);
  await search.getByRole("button", { name: "Procurar" }).click();
  await search.getByRole("button", { name: /^Registrar pedido: / }).click();
  const sheet = page.getByRole("dialog", { name: "Registrar pedido" });
  await sheet.getByRole("radio", { name: "Apagar dados" }).click();
  await sheet.getByRole("button", { name: "Registrar pedido" }).click();
  await expect(search.getByText(/^Pedido enviado à imobiliária\./)).toBeVisible();
}

const openRequests = async (owner: BrowserContext) =>
  (await get<Schemas["BrokerRequestDto"][]>(owner, "/broker-requests")).map(({ customer_name, place }) => [customer_name, place]);

test("requests of customers are recorded and answered by both sides, with a yes and a no", async ({ context, newContext }) => {
  const owner = await signUpAgency(context, "Ana");
  const broker = await newContext();
  const bruno = await joinAccount(context, broker, "Bruno", "broker");
  const [yes, no, erased, contested] = [
    await register(broker, "Sara Inventada"),
    await register(broker, "Nilo Inventado"),
    await register(broker, "Eva Inventada"),
    await register(broker, "Kaio Inventado"),
  ];
  await openHeld(broker, yes.id, "Casa da Sara");
  const departure = await leave(broker, bruno);
  await withErasuresApplied(() => takeMail(bruno.email, "Clientes esperam por você no Imobflix").then(() => {}));

  const [own, agency] = [await broker.newPage(), await context.newPage()];
  await test.step("the agency says yes to one and no to the other, and who left reads neither", async () => {
    for (const customer of [yes, no]) await recordByThePage(own, broker, departure, customer);
    expect((await openRequests(context)).map(([, place]) => place).sort()).toEqual(["held", "left"]);
    await agency.goto("/configuracoes/membros/saidas");
    await button(agency, /^Apagar dados: pedido de Sara/).click();
    let sheet = agency.getByRole("dialog");
    await sheet.getByLabel("Senha atual", { exact: true }).fill(owner.password);
    await sheet.getByRole("button", { name: "Apagar dados" }).click();
    await expect(agency.getByText("Pedido para apagar aceito.")).toBeVisible();
    await button(agency, /^Recusar: pedido de Nilo/).click();
    sheet = agency.getByRole("dialog", { name: /^Recusar o pedido de/ });
    await sheet.getByLabel("Motivo").fill("Motivo só da imobiliária");
    await sheet.getByRole("button", { name: "Recusar pedido" }).click();
    await expect(agency.getByText("Pedido recusado.")).toBeVisible();
    expect(await openRequests(context)).toEqual([]);
    await own.reload();
    await expect(own.getByRole("main")).not.toContainText(/Motivo só da imobiliária|recus/);
  });

  await test.step("the agency records two, and who left erases one and contests the other", async () => {
    for (const { cpf, name } of [erased, contested]) {
      const [found] = await send<Schemas["FoundCustomerDto"][]>(context, "POST", "/member-departures/search", { number: cpf, name });
      expect(found, name).toMatchObject({ departure_id: departure });
      const path = `/member-departures/${departure}/customers/${found.contact_id}/requests`;
      const denied = await call<Failure>(context, "POST", path, { kind: "erasure", current_password: "Senha-errada-1!" });
      expect([denied.status, denied.body.error.field]).toEqual([422, "current_password"]);
      await send(context, "POST", path, { kind: "erasure", current_password: owner.password });
    }
    await own.reload();
    await button(own, /^Apagar dados: .* Eva/).click();
    let sheet = own.getByRole("dialog");
    await sheet.getByLabel("Senha atual", { exact: true }).fill(bruno.password);
    await sheet.getByRole("button", { name: "Apagar dados" }).click();
    await expect(own.getByText("Dados apagados.")).toBeVisible();
    await button(own, /^Contestar: .* Kaio/).click();
    sheet = own.getByRole("dialog");
    await sheet.getByLabel("Motivo da contestação").fill("Motivo só de quem saiu");
    await sheet.getByRole("button", { name: "Enviar contestação" }).click();
    await expect(own.getByText(/^Você contestou em/)).toBeVisible();
  });

  await test.step("only who was not erased arrives", async () => {
    await send(broker, "POST", "/workspaces", { name: bruno.account, document_type: "cpf", document: bruno.cpf });
    const names = async () => (await get<Contact[]>(broker, "/contacts?per_page=100")).map(({ name }) => name).sort();
    await withErasuresApplied(async () => {
      await expect.poll(names, { timeout: 40_000 }).toEqual([contested.name, no.name].sort());
      await expect.poll(async () => (await get<Contact>(context, `/contacts/${yes.id}`)).name, { timeout: 40_000 }).not.toBe(yes.name);
    });
    expect(await names()).toEqual([contested.name, no.name].sort());
  });
});

test("a hold that ends with the yes open erases nothing until the owner reads it again", async ({ context, newContext }) => {
  const owner = await signUpAgency(context, "Ana");
  const broker = await newContext();
  const bruno = await joinAccount(context, broker, "Bruno", "broker");
  const customer = await register(broker, "Hugo Inventado");
  const deal = await openHeld(broker, customer.id, "Casa do Hugo");
  const departure = await leave(broker, bruno);
  await recordByThePage(await broker.newPage(), broker, departure, customer);

  const page = await context.newPage();
  await page.goto("/configuracoes/membros/saidas");
  await button(page, /^Apagar dados: pedido de Hugo/).click();
  const sheet = page.getByRole("dialog");
  const password = sheet.getByLabel("Senha atual", { exact: true });
  await expect(sheet.getByText(/^Todos os dados do cliente são apagados/)).toBeVisible();
  await password.fill(owner.password);
  await release(context, deal);
  const answers: number[] = [];
  page.on("response", (response) => {
    if (/\/broker-requests\/[^/]+\/answer$/.test(response.url())) answers.push(response.status());
  });
  await sheet.getByRole("button", { name: "Apagar dados" }).click();

  await expect(sheet.getByText(/^A situação deste cliente mudou .* nada foi apagado\. Leia de novo o que será apagado\.$/)).toBeVisible();
  await expect(sheet.getByText(/^A cópia que ficou na imobiliária é apagada/)).toBeVisible();
  await expect(password).toHaveValue("");
  expect(answers).toEqual([409]);
  expect(await openRequests(context)).toEqual([["Hugo I.", "left"]]);

  await password.fill(owner.password);
  await sheet.getByRole("button", { name: "Apagar dados" }).click();
  await expect(page.getByText("Pedido para apagar aceito.")).toBeVisible();
  expect(answers).toEqual([409, 204]);
  expect(await openRequests(context)).toEqual([]);

  await test.step("only the copy of the agency goes: the customer still arrives", async () => {
    await send(broker, "POST", "/workspaces", { name: bruno.account, document_type: "cpf", document: bruno.cpf });
    const names = async () => (await get<Contact[]>(broker, "/contacts")).map(({ name }) => name);
    await withErasuresApplied(() => expect.poll(names, { timeout: 40_000 }).toEqual([customer.name]));
  });
});

test("nobody outside the departure reads or answers anything of it", async ({ context, newContext }) => {
  await signUpAgency(context, "Ana");
  const [broker, colleague, agency, individual] = [await newContext(), await newContext(), await newContext(), await newContext()];
  const bruno = await joinAccount(context, broker, "Bruno", "broker");
  const caio = await joinAccount(context, colleague, "Caio", "broker");
  const olga = await signUpAgency(agency, "Olga");
  const iris = await signUpOwner(individual, "Iris");
  const held = await register(broker, "Hugo Inventado");
  const goes = await register(broker, "Bia Inventada");
  const deal = await openHeld(broker, held.id, "Casa do Hugo");
  const departure = await leave(broker, bruno);
  await send(broker, "POST", `/departures/${departure}/customers/${held.id}/requests`, { kind: "erasure" });
  const [{ id: request }] = await get<Schemas["BrokerRequestDto"][]>(context, "/broker-requests");
  await send(context, "POST", `/member-departures/${departure}/customers/${goes.id}/requests`, {
    kind: "correction",
    note: "Endereço",
    current_password: null,
  });
  const [{ id: question }] = await get<Schemas["CustomerRequestDto"][]>(broker, `/departures/${departure}/requests`);
  await send(context, "POST", `/member-departures/${departure}/deals/${deal}/commission`, {
    commission: { amount_cents: 100_000 },
    replaces_id: null,
  });
  const { commission } = await settled(broker, `/departures/${departure}`, deal);

  const seen = async () => [
    await get(context, `/member-departures/${departure}`),
    await get(context, "/broker-requests"),
    await get(broker, `/departures/${departure}`),
    await get(broker, `/departures/${departure}/requests`),
    await settled(broker, `/departures/${departure}`, deal),
  ];
  const before = await seen();
  const ofTheAgency = (current_password: string) =>
    [
      ["GET", `/member-departures/${departure}`],
      ["POST", `/member-departures/${departure}/customers/${goes.id}/requests`, { kind: "erasure", current_password }],
      ["POST", `/member-departures/${departure}/deals/${deal}/commission`, { commission: { amount_cents: 1 }, replaces_id: commission!.id }],
      ["POST", `/member-departures/${departure}/deals/${deal}/contest-answer`, { answer: "kept" }],
      ["POST", `/broker-requests/${request}/answer`, { answer: "done", current_password, saw_held: true }],
      ["POST", `/deals/${deal}/release`, { version: 1, confirms_customer_leaves: true, confirms_deal_leaves: true }],
    ] as const;
  const ofWhoLeft = (current_password: string) =>
    [
      ["GET", `/departures/${departure}`],
      ["GET", `/departures/${departure}/requests`],
      ["POST", `/departures/${departure}/customers/search`, { number: held.cpf }],
      ["POST", `/departures/${departure}/customers/${goes.id}/requests`, { kind: "erasure" }],
      ["POST", `/departures/${departure}/requests/${question}/answer`, { answer: "done", current_password, saw_arrival: false }],
      ["POST", `/departures/${departure}/deals/${deal}/commission-answer`, { commission_id: commission!.id, answer: "accepted" }],
      ["POST", `/departures/${departure}/deals/${deal}/contest`, { reason: "Motivo inventado" }],
    ] as const;

  for (const [who, name, password] of [
    [colleague, "a colleague", caio.password],
    [agency, "another agency", olga.password],
    [individual, "an individual account", iris.password],
    [broker, "who left", bruno.password],
  ] as const) {
    await test.step(name, async () => {
      const routes = who === broker ? ofTheAgency(password) : [...ofTheAgency(password), ...ofWhoLeft(password)];
      for (const [method, path, body] of routes) {
        const { status } = await call(who, method, path, body);
        expect([403, 404], `${name}: ${method} ${path} ${status}`).toContain(status);
      }
      for (const list of ["/departures", "/member-departures", "/broker-requests"]) {
        const { body } = await call(who, "GET", list);
        if (who !== broker) expect(JSON.stringify(body)).not.toContain(departure);
      }
      const found = await call<{ data?: unknown[] }>(who, "POST", "/member-departures/search", { number: goes.cpf, name: goes.name });
      expect(found.status === 200 ? found.body.data : [], name).toEqual([]);
    });
  }
  await test.step("the owner does not answer for who left", async () => {
    for (const [method, path, body] of ofWhoLeft("Senha-errada-1!")) expect((await call(context, method, path, body)).status, path).toBe(404);
  });
  expect(await seen()).toEqual(before);

  const page = await agency.newPage();
  for (const path of ["/configuracoes/membros/saidas", "/configuracoes/seguranca/saidas"]) {
    await page.goto(`${path}/${departure}`);
    await expect(page.getByText("Saída não encontrada")).toBeVisible();
  }
});
