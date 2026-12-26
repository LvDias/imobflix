import type { BrowserContext, Page } from "@playwright/test";
import { authenticator, databaseDump, endHoldTerm, newCpf, takeMail, tellAgain, webUrl, withErasuresApplied } from "./stack";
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
  shownAccount,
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
// A skipped case proves nothing, so a stack without departures fails here.
test.beforeAll(() => {
  const off = ["DEPARTURES_ENABLED", "DEPARTURE_PACKAGES_ENABLED"].filter((name) => process.env[name] !== "true");
  if (off.length > 0) throw new Error(`${off.join(" and ")} must be true here and in the stack, as \`make e2e-stack\` does`);
});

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

/** The API of another test may book this e-mail and be stopped before it sends it: only then it is asked for again. */
async function takeWaitingMail(departure: string, { email }: Person) {
  let text = "";
  let isAgain = false;
  await expect(async () => {
    if (isAgain) tellAgain(departure);
    isAgain = true;
    await withErasuresApplied(async () => {
      text = await takeMail(email, "Sua saída da imobiliária: falta um passo");
    });
  }).toPass({ timeout: 100_000 });
  return text;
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
      expect([403, 404], path).toContain((await call(broker, "GET", path)).status);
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
  expect([403, 404]).toContain((await call(removed, "GET", `/contacts/${customer.id}`)).status);
  await takeMail(caio.email, "Sua participação em uma imobiliária terminou");
});

test("a held deal has its commission and its contest answered, and ends closed, lost, released or by its term", async ({
  context,
  newContext,
}) => {
  await signUpAgency(context, "Ana");
  const broker = await newContext();
  const bruno = await joinAccount(context, broker, "Bruno", "broker");
  const [closed, lost, released, expired, refused, accepted] = [
    await register(broker, "Fábio Inventado"),
    await register(broker, "Paula Inventada"),
    await register(broker, "Lia Inventada"),
    await register(broker, "Téo Inventado"),
    await register(broker, "Rui Inventado"),
    await register(broker, "Ada Inventada"),
  ];
  const sale = await openHeld(broker, closed.id, "Casa do Fábio");
  const loss = await openHeld(broker, lost.id, "Casa da Paula");
  const freed = await openHeld(broker, released.id, "Casa da Lia");
  const late = await openHeld(broker, expired.id, "Casa do Téo");
  const before = await openHeld(broker, refused.id, "Casa do Rui");
  const asked = await openHeld(broker, accepted.id, "Casa da Ada");
  for (const id of [before, asked]) {
    const { version } = await get<Deal>(context, `/deals/${id}`);
    await send(context, "POST", `/deals/${id}/lose`, { version, reason: "gave_up" });
  }
  const departure = await leave(broker, bruno);
  const [theirs, ours] = [`/departures/${departure}`, `/member-departures/${departure}`];

  const own = await broker.newPage();
  await own.goto(`/configuracoes/seguranca/saidas/${departure}`);
  const agency = await context.newPage();
  await agency.goto(`/configuracoes/membros/saidas/${departure}`);
  await expect(region(agency, "Negócios retidos").getByRole("listitem")).toHaveCount(4);

  const record = async (opener: string, option: string, field: string, value: string, who = closed.name) => {
    await button(agency, `${opener}: ${who}`).click();
    const sheet = agency.getByRole("dialog", { name: opener });
    await sheet.getByRole("radio", { name: option, exact: true }).click();
    await sheet.getByLabel(field, { exact: true }).fill(value);
    await sheet.getByRole("button", { name: "Salvar" }).click();
    await expect(sheet).toHaveCount(0);
  };
  const answer = async (label: string, who = "Fábio") => {
    await own.reload();
    await button(own, new RegExp(`^${label}: comissão de ${who}`)).click();
    await own.getByRole("alertdialog").getByRole("button", { name: label }).click();
  };

  const start = await context.newPage();
  // On the first page, after the notices were seen, and in the row of this departure: nothing else waits in this account.
  const expectWaiting = async (deals: number) => {
    await start.goto("/clientes/avisos");
    await expect(heading(start, /^Avisos/)).toBeVisible();
    await start.goto("/");
    await expect(region(start, /^Para hoje/)).toBeVisible();
    const line = region(start, /^Esperam por você em Quem saiu/);
    if (deals === 0) return expect(line).toHaveCount(0);
    await expect(line).toHaveAccessibleName(`Esperam por você em Quem saiu (${deals})`);
    await line.getByRole("link", { name: "Ver em Quem saiu" }).click();
    await expect(start.getByText(`Esperam por você: ${deals}`, { exact: true })).toBeVisible();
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

  await test.step("a hold is contested and kept, and the commission of a deal lost before the departure is refused or accepted", async () => {
    await button(own, /^Contestar a retenção: Lia/).click();
    let sheet = own.getByRole("dialog");
    await sheet.getByLabel("Motivo").fill("A proposta foi recusada");
    await sheet.getByRole("button", { name: "Enviar contestação" }).click();
    await expect(sheet).toHaveCount(0);
    for (const [who, value] of [["Rui", "500,00"], ["Ada", "750,00"]]) {
      await button(own, new RegExp(`^Contestar e pedir comissão: ${who}`)).click();
      sheet = own.getByRole("dialog");
      await sheet.getByLabel("Motivo").fill("O cliente ainda queria");
      await sheet.getByRole("radio", { name: "Valor", exact: true }).click();
      await sheet.getByLabel("Valor em reais").fill(value);
      await sheet.getByRole("button", { name: "Enviar contestação" }).click();
      await expect(sheet).toHaveCount(0);
    }

    await agency.reload();
    await expect(agency.getByText("A proposta foi recusada")).toBeVisible();
    await expectWaiting(3);
    for (const [label, title] of [["Manter retido", "Casa da Lia"], ["Recusar", "Casa do Rui"], ["Aceitar comissão", "Casa da Ada"]]) {
      const row = agency.getByRole("listitem").filter({ hasText: title });
      await row.getByRole("button", { name: new RegExp(`^${label}: `) }).click();
      await agency.getByRole("alertdialog").getByRole("button", { name: label }).click();
      await expect(row.getByRole("button", { name: new RegExp(`^${label}: `) })).toHaveCount(0);
    }
    await expectWaiting(0);
    const contestOf = async (id: string) => (await settled(broker, theirs, id)).contest;
    expect(await contestOf(freed)).toMatchObject({ answer: "kept", asked: null });
    expect(await contestOf(before)).toMatchObject({ answer: "refused", asked: { amount_cents: 50_000 } });
    expect(await contestOf(asked)).toMatchObject({ answer: "accepted", asked: { amount_cents: 75_000 } });
    await own.reload();
    await expect(own.getByText(/^A imobiliária manteve a retenção em/)).toBeVisible();
    await expect(own.getByText(/^A imobiliária recusou em/)).toBeVisible();
    await expect(own.getByText(/^A imobiliária aceitou em/)).toBeVisible();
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

  await test.step("a hold that ended waits for its commission, and again when who left does not agree", async () => {
    await expectWaiting(2);
    await agency.reload();
    await record("Registrar comissão", "Valor", "Valor em reais", "800,00", "Casa da Paula");
    await expectWaiting(1);
    await answer("Não concordo", "(Paula|Casa da Paula)");
    await expect(own.getByText(/^Você não concordou em/)).toBeVisible();
    await expectWaiting(2);
    await agency.reload();
    await record("Alterar comissão", "Valor", "Valor em reais", "900,00", "Casa da Paula");
    await expectWaiting(1);
  });

  await test.step("after its last day a hold no longer closes, and the routine takes the customer and the deal", async () => {
    const { version, property_title } = await get<Deal>(context, `/deals/${late}`);
    endHoldTerm(departure, late);
    const tooLate = await call(context, "POST", `/deals/${late}/close`, {
      version,
      property_title,
      sale_value_cents: 35_000_000,
      fee: { amount_cents: 910_000 },
      closed_on: today,
      confirms_customer_leaves: true,
    });
    // Not found if the routine of another test already took it. That it was not closed is read in the next step.
    expect([404, 409], JSON.stringify(tooLate.body)).toContain(tooLate.status);
    await withErasuresApplied(() =>
      expect.poll(async () => (await call(context, "GET", `/deals/${late}`)).status, { timeout: 40_000 }).toBe(404),
    );
    expect((await call(context, "GET", `/contacts/${expired.id}`)).status).toBe(404);
  });

  await test.step("who left reads how each hold ended, never why nor by whom", async () => {
    const states = await Promise.all([sale, loss, freed, late].map(async (id) => (await settled(broker, theirs, id)).hold?.state));
    expect(states).toEqual(["closed", "returned", "returned", "returned"]);
    await own.reload();
    await expect(region(own, "Negócios retidos").getByText(/^Devolvido em/)).toHaveCount(3);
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
    expect(await takeWaitingMail(departure, bruno)).toContain("1 cliente que você trouxe espera");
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

type Asked = { note: string } | { password?: string };

/** Finds a customer by a whole number and records what they asked for, on the page of either side. */
async function recordOnPage(page: Page, title: string, number: string, name: string | undefined, asked: Asked) {
  const search = region(page, title);
  // The one of the agency is a closed line.
  if (title === "Procurar cliente que saiu") await search.getByRole("button", { name: title }).click();
  await search.getByLabel("CPF, CNPJ ou WhatsApp inteiro").fill(number);
  if (name) await search.getByLabel("Nome de quem está pedindo").fill(name);
  await search.getByRole("button", { name: "Procurar", exact: true }).click();
  await search.getByRole("button", { name: /^Registrar pedido: / }).click();
  const sheet = page.getByRole("dialog", { name: "Registrar pedido" });
  await sheet.getByRole("radio", { name: "note" in asked ? "Corrigir dados" : "Apagar dados" }).click();
  if ("note" in asked) await sheet.getByLabel("O que corrigir").fill(asked.note);
  else if (asked.password) await sheet.getByLabel("Senha atual", { exact: true }).fill(asked.password);
  // Only the agency types a password, and what it had goes at once.
  await sheet.getByRole("button", { name: "password" in asked ? "Registrar e apagar" : "Registrar pedido" }).click();
  await expect(search.getByText(/^Pedido (enviado à imobiliária|registrado)\./)).toBeVisible();
}

async function recordByThePage(page: Page, departure: string, customer: Customer, asked: Asked = {}) {
  await page.goto(`/configuracoes/seguranca/saidas/${departure}`);
  await recordOnPage(page, "Registrar pedido de um cliente", customer.cpf, undefined, asked);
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
  await takeWaitingMail(departure, bruno);

  const [own, agency] = [await broker.newPage(), await context.newPage()];
  await test.step("the agency says yes to one and no to the other, and who left reads neither", async () => {
    for (const customer of [yes, no]) await recordByThePage(own, departure, customer);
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
    const read = own.waitForResponse((response) => response.url().endsWith(`/departures/${departure}/requests`));
    await own.reload();
    expect(await (await read).text()).not.toContain("Motivo");
    await expect(region(own, "Negócios retidos").getByText("Casa da Sara")).toBeVisible();
    await expect(region(own, "Registrar pedido de um cliente")).toBeVisible();
    await expect(own.getByRole("main")).not.toContainText(/Motivo só da imobiliária|recusou|recusad/i);
  });

  await test.step("the agency records two, and who left erases one and contests the other", async () => {
    const [found] = await send<Schemas["FoundCustomerDto"][]>(context, "POST", "/member-departures/search", { number: erased.cpf, name: erased.name });
    expect(found).toMatchObject({ departure_id: departure });
    const path = `/member-departures/${departure}/customers/${found.contact_id}/requests`;
    const denied = await call<Failure>(context, "POST", path, { kind: "erasure", current_password: "Senha-errada-1!" });
    expect([denied.status, denied.body.error.field]).toEqual([422, "current_password"]);
    for (const { whatsapp, name } of [erased, contested]) {
      await agency.goto("/configuracoes/membros/saidas");
      await recordOnPage(agency, "Procurar cliente que saiu", whatsapp, name, { password: owner.password });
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
  await recordByThePage(await broker.newPage(), departure, customer);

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
  // Before the second yes no routine may erase it, not even with the package ready.
  const ofTheAgency = () => databaseDump().split("\n").find((line) => line.startsWith("INSERT INTO customers.contacts ") && line.includes(customer.id));
  expect(ofTheAgency()).toContain(customer.name);

  await password.fill(owner.password);
  await sheet.getByRole("button", { name: "Apagar dados" }).click();
  await expect(page.getByText("Pedido para apagar aceito.")).toBeVisible();
  expect(answers).toEqual([409, 204]);
  expect(await openRequests(context)).toEqual([]);

  await test.step("only the copy of the agency goes: the customer still arrives", async () => {
    await send(broker, "POST", "/workspaces", { name: bruno.account, document_type: "cpf", document: bruno.cpf });
    const names = async () => (await get<Contact[]>(broker, "/contacts")).map(({ name }) => name);
    // The yes already erased the copy of the agency if the routine of another test had checked the package.
    await withErasuresApplied(() => expect.poll(names, { timeout: 40_000 }).toEqual([customer.name]));
    // It waits for the checked package, which may come after this routine: the next one tries again.
    await withErasuresApplied(() => expect.poll(ofTheAgency, { timeout: 40_000 }).not.toContain(customer.name));
    for (const private_ of [customer.whatsapp, customer.cpf]) expect(ofTheAgency()).not.toContain(private_);
  });
});

test("nobody outside the departure reads or answers anything of it", async ({ context, newContext }) => {
  await signUpAgency(context, "Ana");
  const [broker, colleague, agency, individual, other] = await Promise.all(Array.from({ length: 5 }, () => newContext()));
  const bruno = await joinAccount(context, broker, "Bruno", "broker");
  const caio = await joinAccount(context, colleague, "Caio", "broker");
  const olga = await signUpAgency(agency, "Olga");
  const iris = await signUpOwner(individual, "Iris");
  const held = await register(broker, "Hugo Inventado");
  const goes = await register(broker, "Bia Inventada");
  const deal = await openHeld(broker, held.id, "Casa do Hugo");
  const contested = await openHeld(broker, held.id, "Sala do Hugo");
  const davi = await joinAccount(context, other, "Davi", "broker");
  const ofDavi = await register(other, "Dora Inventada");
  await openHeld(other, ofDavi.id, "Casa da Dora");
  const departure = await leave(broker, bruno);
  const departureOfDavi = await leave(other, davi);
  await send(broker, "POST", `/departures/${departure}/customers/${held.id}/requests`, { kind: "erasure" });
  await send(broker, "POST", `/departures/${departure}/deals/${contested}/contest`, { reason: "Motivo inventado" });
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
      ["POST", `/member-departures/${departure}/deals/${contested}/contest-answer`, { answer: "kept" }],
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

  for (const [who, name, password, found] of [
    [colleague, "a colleague", caio.password, [403, undefined]],
    [agency, "another agency", olga.password, [200, []]],
    [individual, "an individual account", iris.password, [403, undefined]],
    [broker, "who left", bruno.password, [403, undefined]],
    [other, "somebody else who left", davi.password, [403, undefined]],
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
      const { status, body } = await call<{ data?: unknown[] }>(who, "POST", "/member-departures/search", { number: goes.cpf, name: goes.name });
      expect([status, body.data], name).toEqual(found);
    });
  }
  await test.step("each of the two who left reads only their own departure", async () => {
    for (const [who, own, others] of [[broker, departure, departureOfDavi], [other, departureOfDavi, departure]] as const) {
      expect((await get<{ id: string }[]>(who, "/departures")).map(({ id }) => id)).toEqual([own]);
      expect((await call(who, "GET", `/departures/${others}`)).status).toBe(404);
      expect((await call(who, "GET", `/departures/${others}/requests`)).status).toBe(404);
    }
  });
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

test("a correction is recorded on the page of each side, and the other one solves it", async ({ context, newContext }) => {
  await signUpAgency(context, "Ana");
  const broker = await newContext();
  const bruno = await joinAccount(context, broker, "Bruno", "broker");
  const [byTheAgency, byTheBroker] = [await register(broker, "Sara Inventada"), await register(broker, "Nilo Inventado")];
  const departure = await leave(broker, bruno);
  const [own, agency] = [await broker.newPage(), await context.newPage()];

  await test.step("the agency records one, and who left solves it", async () => {
    await agency.goto("/configuracoes/membros/saidas");
    await recordOnPage(agency, "Procurar cliente que saiu", byTheAgency.cpf, byTheAgency.name, { note: "O endereço mudou" });
    await own.goto(`/configuracoes/seguranca/saidas/${departure}`);
    await expect(own.getByText("O que corrigir: O endereço mudou")).toBeVisible();
    await button(own, /^Já resolvi: correção de Sara/).click();
    await own.getByRole("alertdialog").getByRole("button", { name: "Já resolvi" }).click();
    await expect(own.getByText(/^Você resolveu em/)).toBeVisible();
    const requests = await get<Schemas["CustomerRequestDto"][]>(broker, `/departures/${departure}/requests`);
    expect(requests).toMatchObject([{ kind: "correction", answer: "done", note: null }]);
  });

  await test.step("who left records the other, and the agency solves it", async () => {
    await recordByThePage(own, departure, byTheBroker, { note: "O nome está errado" });
    await agency.goto("/configuracoes/membros/saidas");
    await expect(agency.getByText("O que corrigir: O nome está errado")).toBeVisible();
    await button(agency, /^Já resolvi: pedido de Nilo/).click();
    await agency.getByRole("dialog").getByRole("button", { name: "Já resolvi" }).click();
    await expect(agency.getByText("Pedido resolvido.")).toBeVisible();
    expect(await openRequests(context)).toEqual([]);
  });
});

async function sendFile(context: BrowserContext, kind: string, target: { contact_id: string } | { deal_id: string }, name: string, data: Buffer) {
  const query = new URLSearchParams({ kind, ...target });
  const response = await context.request.post(`${webUrl}/api/contact-documents?${query}`, {
    headers: { Origin: webUrl, "X-File-Name": name, "Content-Type": "application/octet-stream", ...(await shownAccount(context)) },
    data,
  });
  expect(response.status(), await response.text()).toBe(201);
  return ((await response.json()) as Schemas["ContactDocumentResponse"]).data.id;
}

test("the customer arrives with what the broker recorded, nothing of a colleague, and files that open the same", async ({ context, newContext }) => {
  await signUpAgency(context, "Ana");
  const [broker, colleague] = [await newContext(), await newContext()];
  const bruno = await joinAccount(context, broker, "Bruno", "broker");
  const caio = await joinAccount(context, colleague, "Caio", "broker");
  const [brunoId, caioId] = [await memberId(context, bruno.name), await memberId(context, caio.name)];
  const goes = await register(broker, "Bia Inventada");
  const ofCaio = await register(colleague, "Cora Inventada");

  const alone = await openDeal(broker, goes.id, "Casa do Bruno");
  const shared = await openDeal(broker, goes.id, "Casa dos dois");
  const hidden = await openDeal(context, goes.id, "Cobertura do colega");
  const change = async (id: string, data: object) =>
    send(context, "PATCH", `/deals/${id}`, { version: (await get<Deal>(context, `/deals/${id}`)).version, ...data });
  await change(shared, {
    assignee_ids: [brunoId, caioId],
    parties: [{ contact_id: goes.id, role: "buyer" }, { contact_id: ofCaio.id, role: "co_buyer" }],
  });
  await change(hidden, { assignee_ids: [caioId] });

  const pdf = (text: string) => Buffer.from(`%PDF-1.7\n${text}\n${"0123456789".repeat(20_000)}`);
  const files = new Map([["rg-do-bruno.pdf", pdf("documento")], ["renda-do-bruno.pdf", pdf("renda")]]);
  const oldFiles = [
    await sendFile(broker, "identity", { contact_id: goes.id }, "rg-do-bruno.pdf", files.get("rg-do-bruno.pdf")!),
    await sendFile(broker, "proof_of_income", { deal_id: alone }, "renda-do-bruno.pdf", files.get("renda-do-bruno.pdf")!),
    await sendFile(broker, "contract", { deal_id: alone }, "contrato-da-imobiliaria.pdf", pdf("contrato")),
  ];
  const record = async (who: BrowserContext, assignee_id: string, owner: string, deal_id: string) => {
    const occurred_at = new Date().toISOString();
    await send(who, "POST", "/activities", { deal_id, kind: "note", occurred_at, text: `Nota do ${owner}` });
    await send(who, "POST", "/follow-ups", { action: `Tarefa do ${owner}`, due_on: today, assignee_id, contact_id: goes.id, deal_id });
  };
  await record(broker, brunoId, "Bruno", alone);
  for (const deal of [shared, hidden]) {
    await record(colleague, caioId, "Caio", deal);
    await sendFile(colleague, "proof_of_income", { deal_id: deal }, "renda-do-caio.pdf", pdf("do colega"));
  }

  // A colleague who opens only a deal writes nothing on the customer itself: the agency does.
  for (const [who, text] of [[broker, "Nota do Bruno no cliente"], [context, "Nota da imobiliária no cliente"]] as const) {
    await send(who, "POST", "/activities", { contact_id: goes.id, kind: "note", occurred_at: new Date().toISOString(), text });
  }
  await sendFile(context, "identity", { contact_id: goes.id }, "rg-da-imobiliaria.pdf", pdf("da imobiliária"));

  const departure = await leave(broker, bruno);
  await send(broker, "POST", "/workspaces", { name: bruno.account, document_type: "cpf", document: bruno.cpf });
  const contacts = () => get<Contact[]>(broker, "/contacts?per_page=100");
  await withErasuresApplied(() => expect.poll(async () => (await contacts()).map(({ name }) => name), { timeout: 40_000 }).toEqual([goes.name]));

  const [{ id }] = await contacts();
  const documents = await get<Schemas["ContactDocumentDto"][]>(broker, `/contact-documents?contact_id=${id}`);
  const deals = await get<{ id: string; property_title: string }[]>(broker, `/deals?contact_id=${id}&per_page=100`);
  const reads: Record<string, string> = {};
  const read = async (method: string, path: string) => {
    const { status, body } = await call(broker, method, path);
    expect(status, path).toBe(200);
    reads[path] = JSON.stringify(body);
  };
  for (const path of [`/contacts/${id}`, `/contacts/${id}/timeline?per_page=100`, `/contacts/${id}/arrival`, `/follow-ups?contact_id=${id}`, "/contacts?per_page=100", "/deals?per_page=100", `/departures/${departure}`]) {
    await read("GET", path);
  }
  for (const deal of deals) for (const path of [`/deals/${deal.id}`, `/deals/${deal.id}/timeline?per_page=100`, `/contact-documents?deal_id=${deal.id}`]) await read("GET", path);
  await read("POST", `/contacts/${id}/exports`);

  await test.step("everything of the broker is there", async () => {
    const exported = reads[`/contacts/${id}/exports`];
    for (const own of ["Nota do Bruno", "Tarefa do Bruno", "rg-do-bruno.pdf", "renda-do-bruno.pdf", "Casa do Bruno"]) expect(exported, own).toContain(own);
    expect(reads[`/contacts/${id}/timeline?per_page=100`]).toContain("Nota do Bruno no cliente");
    expect(reads[`/follow-ups?contact_id=${id}`]).toContain("Tarefa do Bruno");
  });
  await test.step("the deal of the colleague follows its customer, without what the colleague wrote", async () => {
    expect(deals.map(({ property_title }) => property_title).sort()).toEqual(["Casa do Bruno", "Casa dos dois", "Cobertura do colega"]);
    for (const deal of deals.filter(({ property_title }) => property_title !== "Casa do Bruno")) {
      const timeline = (JSON.parse(reads[`/deals/${deal.id}/timeline?per_page=100`]) as { data: { type: string }[] }).data;
      expect(timeline.filter(({ type }) => type === "record")).toMatchObject([{ kind: "note", text: null, author: null }]);
    }
    for (const [path, text] of Object.entries(reads)) {
      for (const word of ["do Caio", "do-caio", caio.name, caioId, ofCaio.name, ofCaio.id, ofCaio.cpf, ofCaio.whatsapp, "da-imobiliaria", "Nota da imobiliária"]) {
        expect(text, `${path}: ${word}`).not.toContain(word);
      }
    }
  });
  await test.step("each file opens with the same content, and the old one is nobody's", async () => {
    const all = [...documents, ...(await Promise.all(deals.map((deal) => get<Schemas["ContactDocumentDto"][]>(broker, `/contact-documents?deal_id=${deal.id}`)))).flat()];
    for (const [name, content] of files) {
      const file = all.find(({ file_name }) => file_name === name)!;
      expect(oldFiles).not.toContain(file.id);
      const { url } = await send<Schemas["ContactDocumentLinkDto"]>(broker, "POST", `/contact-documents/${file.id}/reveals`);
      expect(content.equals(Buffer.from(await (await fetch(url)).arrayBuffer())), name).toBe(true);
    }
    for (const old of oldFiles) expect((await call(broker, "POST", `/contact-documents/${old}/reveals`)).status).toBe(404);
  });
});

test("the agency reads the same before who left has an account and after the customer arrives there", async ({ context, newContext }) => {
  await signUpAgency(context, "Ana");
  const broker = await newContext();
  const bruno = await joinAccount(context, broker, "Bruno", "broker");
  const [goes, held] = [await register(broker, "Bia Inventada"), await register(broker, "Hugo Inventado")];
  await openDeal(broker, goes.id, "Casa da Bia");
  await openHeld(broker, held.id, "Casa do Hugo");
  const departure = await leave(broker, bruno);
  await send(broker, "POST", `/departures/${departure}/customers/${goes.id}/requests`, { kind: "correction", note: "Endereço" });
  await takeWaitingMail(departure, bruno);

  const page = await context.newPage();
  const audit = () => get<Schemas["AuditRecordDto"][]>(context, "/audit-records?per_page=100");
  const search = () => send(context, "POST", "/member-departures/search", { number: goes.cpf, name: goes.name });
  const seen = async () => {
    const texts: string[] = [];
    for (const [path, ready] of [["/configuracoes/membros/saidas", "Casa"], [`/configuracoes/membros/saidas/${departure}`, "Casa do Hugo"]]) {
      await page.goto(path);
      await expect(page.getByText(path.endsWith("saidas") ? /^Pedido para corrigir dados de/ : ready).first()).toBeVisible();
      await expect(page.getByRole("link", { name: /^Ver (saída|negócio) de/ }).first()).toBeVisible();
      texts.push(await page.getByRole("main").innerText());
    }
    const reads = [];
    for (const path of ["/member-departures", `/member-departures/${departure}`, "/broker-requests", "/members", "/notifications"]) reads.push((await call(context, "GET", path)).body);
    return { texts, reads, found: await search() };
  };

  const before = await seen();
  // The search is the last thing done: once it is in the audit, what came before is too.
  await expect.poll(async () => (await audit())[0].entity).toBe("departed_customer_search");
  const audited = await audit();

  await send(broker, "POST", "/workspaces", { name: bruno.account, document_type: "cpf", document: bruno.cpf });
  const names = async () => (await get<Contact[]>(broker, "/contacts")).map(({ name }) => name);
  await withErasuresApplied(() => expect.poll(names, { timeout: 40_000 }).toEqual([goes.name]));

  const after = await seen();
  expect(after).toEqual(before);
  await expect.poll(async () => (await audit()).filter(({ entity }) => entity === "departed_customer_search")).toHaveLength(2);
  const [last, ...earlier] = await audit();
  expect(earlier).toEqual(audited);
  // The id of a search is its own: it never tells whom it found.
  const [found, foundBefore] = [last, audited[0]].map((record) => ({ ...record, id: "", entity_id: "", occurred_at: "" }));
  expect(found).toEqual(foundBefore);
});
