import { randomUUID } from "node:crypto";
import type { BrowserContext, Page } from "@playwright/test";
import { databaseDump, endContestTerm, newCpf, resetLimits, routinesUntil, storeAgencyProperty, webUrl } from "./stack";
import { address, button, call, expect, get, heading, joinAccount, newPhone, region, send, signUpAgency, test, type Schemas } from "./test";

test.describe.configure({ timeout: 300_000 });
// A skipped case proves nothing, so a stack without them fails here.
test.beforeAll(() => {
  const off = ["AGENCY_PROPERTIES_ENABLED", "DEPARTURES_ENABLED", "DEPARTURE_PACKAGES_ENABLED"].filter((name) => process.env[name] !== "true");
  if (off.length > 0) throw new Error(`${off.join(" and ")} must be true here and in the stack, as \`make e2e-stack\` does`);
});

type Erasure = Schemas["ErasureDto"];
type Property = Schemas["PropertyDto"];

const changed = "O que será apagado mudou. Confira a lista e confirme de novo.";
const toConfirm = "/member-departures/erasures-to-confirm";

/** Ana's agency. Bruno brought the customer, who is the only owner of a house of the agency. Caio is a colleague. */
async function signUpTeam(ana: BrowserContext, newContext: () => Promise<BrowserContext>, customer: string) {
  const [bruno, caio] = [await newContext(), await newContext()];
  const { password } = await signUpAgency(ana, "Ana");
  const broker = await joinAccount(ana, bruno, "Bruno", "broker");
  await joinAccount(ana, caio, "Caio", "broker");
  const me = await get<Schemas["CurrentUserDto"]>(ana, "/me");
  const members = await get<Schemas["MemberDto"][]>(ana, "/members?per_page=100");
  const cpf = newCpf();
  const owner = await send<Schemas["ContactDto"]>(bruno, "POST", "/contacts", {
    name: customer,
    whatsapp: newPhone(),
    ownership: "me",
    document: { type: "cpf", value: cpf },
    ...address,
  });
  /** By Bruno, as his pages do. */
  const register = async (title: string) => {
    const { id, version } = await send<Property>(bruno, "POST", "/properties", {
      action_id: randomUUID(),
      belongs_to: "agency",
      title,
      purpose: "sale",
      category: "house",
      state: "GO",
      city: "Goiânia",
      district: "Setor Inventado",
      sale_price_cents: 50_000_000,
    });
    await send(bruno, "PUT", `/properties/${id}/owners`, { version, contact_ids: [owner.id] });
    return id;
  };
  /** What the person comes to own alone after the request, stored where no page has to allow it. */
  const comesToOwn = (title: string, street: string) =>
    storeAgencyProperty(me.workspace!.id, 9, {
      belongs_to: "agency",
      captor: members.find(({ name }) => name === me.name)!.id,
      owner: owner.id,
      title,
      street,
      notes: "Anotação inventada",
    });
  return { bruno, caio, broker, owner, cpf, password, register, comesToOwn };
}

const isEmptied = async (by: BrowserContext, id: string) => Boolean((await get<Property>(by, `/properties/${id}`)).anonymized_at);

const noticesOf = async (by: BrowserContext) =>
  (await get<Schemas["OwnerNoticeDto"][]>(by, "/owner-notices?per_page=100")).filter(({ kind }) => kind === "erasure_items");

/**
 * With the table of each one, for a failure to tell where it stayed. Each secret has a mark of its test alone: the dump
 * has the whole database, and a closed deal of another test keeps the title it was sold with.
 */
const linesWith = (secrets: readonly string[]) =>
  databaseDump().split("\n").filter((line) => secrets.some((secret) => line.includes(secret)));

/** Reads what leaves, and confirms with the password. */
async function confirmItems(page: Page, titles: string[], password: string) {
  const sheet = page.getByRole("dialog", { name: "Conferir o que será apagado" });
  for (const title of titles) await expect(sheet.getByRole("listitem").filter({ hasText: title })).toBeVisible();
  await sheet.getByLabel("Senha atual", { exact: true }).fill(password);
  await sheet.getByRole("button", { name: "Confirmar e apagar" }).click();
  await expect(page.getByText("Confirmado. Os dados são apagados em seguida.")).toBeVisible();
  await expect(sheet).toHaveCount(0);
}

test("nothing of a property is erased with a customer before who asked read that it leaves", async ({ context, newContext }) => {
  const { bruno, caio, owner, password, register, comesToOwn } = await signUpTeam(context, newContext, "Rui Inventado");
  const mark = newPhone();
  const titles = [`Casa Inventada do Lago ${mark}`, `Sobrado Inventado da Serra ${mark}`, `Chácara Inventada do Vale ${mark}`] as const;
  const street = `Rua Inventada do Segredo ${mark}`;
  const secrets = [...titles, street];
  const first = await register(titles[0]);
  const requests = (by: BrowserContext) => get<Erasure[]>(by, `/erasure-requests?contact_id=${owner.id}`);
  const page = await context.newPage();

  const second = await test.step("another person changes the list with the sheet open, and the click asks for nothing", async () => {
    await page.goto(`/clientes/${owner.id}`);
    await button(page, "Pedir para apagar").click();
    const sheet = page.getByRole("dialog", { name: "Pedir para apagar dados" });
    const [house, other] = [titles[0], titles[1]].map((title) => sheet.getByRole("listitem").filter({ hasText: title }));
    await expect(house!).toBeVisible();
    const id = await register(titles[1]);

    const typed = sheet.getByLabel("Senha atual", { exact: true });
    await sheet.getByLabel("Motivo").fill("A pessoa pediu");
    await typed.fill(password);
    await expect(other!).toHaveCount(0);
    const answer = () => page.waitForResponse((response) => response.request().method() === "POST" && response.url().endsWith("/erasure-requests"));
    const refused = answer();
    await sheet.getByRole("button", { name: "Enviar pedido" }).click();
    expect((await refused).status()).toBe(409);
    await expect(sheet.getByText(changed)).toBeVisible();
    await expect(sheet.locator(":focus")).toContainText(changed);
    await expect(typed).toHaveValue("");
    await expect(sheet.getByLabel("Motivo")).toHaveValue("A pessoa pediu");
    await expect(house!).toBeVisible();
    await expect(other!).toBeVisible();
    expect(await requests(context)).toEqual([]);

    await typed.fill(password);
    const accepted = answer();
    await sheet.getByRole("button", { name: "Enviar pedido" }).click();
    expect((await accepted).status()).toBe(201);
    await expect(page.getByText("Pedido enviado. Nada foi apagado ainda.")).toBeVisible();
    return id;
  });

  const third = await test.step("one more after the request stops the whole erasure, and only who can answer is told", async () => {
    const id = comesToOwn(titles[2], street);
    endContestTerm((await requests(context))[0]!.id);
    await routinesUntil(async () => Boolean((await requests(context))[0]?.items_waiting_since));
    expect((await requests(context))[0]).toMatchObject({ status: "open" });
    expect((await requests(bruno))[0]!.items_waiting_since ?? null).toBeNull();
    for (const property of [first, second, id]) expect(await isEmptied(context, property)).toBe(false);
    for (const secret of secrets) expect(linesWith([secret])).not.toEqual([]);
    expect((await get<Schemas["ContactDto"]>(context, `/contacts/${owner.id}`)).name).toBe(owner.name);
    expect(await noticesOf(context)).toMatchObject([{ waits_in_departures: false, about: { contact_id: owner.id } }]);
    expect(await noticesOf(bruno)).toEqual([]);
    for (const by of [bruno, caio]) expect((await call(by, "GET", `/contacts/${owner.id}/erasure-items`)).status).toBe(403);
    return id;
  });

  await test.step("from the first page she reads the three and confirms, and then everything goes", async () => {
    await page.goto("/");
    const row = region(page, /^Pedidos para apagar dados/).getByRole("listitem").filter({ hasText: owner.name });
    await row.getByRole("link", { name: /^Conferir/ }).click();
    await expect(page).toHaveURL(`${webUrl}/clientes/${owner.id}`);
    await expect(heading(page, new RegExp(`^O que será apagado de ${owner.name} mudou\\.`), 3)).toBeVisible();
    await button(page, "Conferir").click();
    await confirmItems(page, [...titles], password);
    await routinesUntil(async () => (await requests(context))[0]?.status === "applied");
    for (const property of [first, second, third]) expect(await isEmptied(context, property)).toBe(true);
    expect(linesWith(secrets)).toEqual([]);
  });
});

/**
 * The broker leaves, the agency records the request, and only then the customer comes to own another property.
 * The agency loses its copy at once when the package of who left is ready, and any test beside this one may start the
 * routines that make it: then `isErased`, as it has to be, and nothing is left to confirm.
 */
async function askWithOneMoreAfter(ana: BrowserContext, newContext: () => Promise<BrowserContext>) {
  const { bruno, caio, broker, owner, cpf, password, register, comesToOwn } = await signUpTeam(ana, newContext, "Nara Inventada");
  const mark = newPhone();
  const titles = [`Casa Inventada da Praia ${mark}`, `Lote Inventado do Morro ${mark}`] as const;
  const street = `Rua Inventada do Segredo ${mark}`;
  const first = await register(titles[0]);
  const waiting = () => get<Schemas["ErasureToConfirmDto"][]>(ana, toConfirm);
  const page = await ana.newPage();

  const departure = await test.step("the broker leaves with the customer, and the house of the agency stays", async () => {
    const { version } = await get<Schemas["DeparturePreviewDto"]>(bruno, "/departure-preview");
    const { id } = await send<{ id: string }>(bruno, "POST", "/member-departures/start", { version, current_password: broker.password });
    expect((await call(ana, "GET", `/contacts/${owner.id}`)).status).toBe(404);
    expect(await isEmptied(ana, first)).toBe(false);
    return id;
  });

  await test.step("the person asks the agency, which reads what leaves before it records the request", async () => {
    await page.goto("/configuracoes/membros/saidas");
    const search = region(page, "Procurar cliente que saiu");
    await search.getByRole("button", { name: /^Procurar cliente que saiu/ }).click();
    await search.getByLabel("CPF, CNPJ ou WhatsApp inteiro").fill(cpf);
    // Some CPFs look like a mobile number, and then the search asks for the name.
    await search.getByLabel("Nome de quem está pedindo").fill(owner.name);
    await search.getByRole("button", { name: "Procurar", exact: true }).click();
    await search.getByRole("button", { name: /^Registrar pedido: / }).click();
    const sheet = page.getByRole("dialog", { name: "Registrar pedido" });
    await sheet.getByRole("radio", { name: "Apagar dados" }).check();
    await expect(sheet.getByRole("listitem").filter({ hasText: titles[0] })).toBeVisible();
    await sheet.getByLabel("Senha atual", { exact: true }).fill(password);
    await sheet.getByRole("button", { name: "Registrar e apagar" }).click();
    await expect(search.getByText("Pedido registrado. A cópia da imobiliária não depende da resposta do corretor: ele responde só sobre a cópia dele.")).toBeVisible();
    expect(await waiting()).toEqual([]);
  });

  const isErasedAtOnce = await isEmptied(ana, first);
  const second = comesToOwn(titles[1], street);
  // Read after the other property is there: from now on, what is not erased has to wait.
  const isErased = await isEmptied(ana, first);
  if (isErased) console.log(`The package was ready: the copy was erased ${isErasedAtOnce ? "by the request" : "by a routine right after it"}.`);
  return { ana, bruno, caio, broker, owner, password, titles, secrets: [...titles, street], first, second, waiting, page, departure, isErased };
}

test("the copy of who left with a broker waits in Quem saiu until what leaves is read again", async ({ newContext }) => {
  let asked = await askWithOneMoreAfter(await newContext(), newContext);
  for (let again = 0; asked.isErased && again < 2; again++) {
    // The request erases only what was confirmed.
    expect(await isEmptied(asked.ana, asked.second)).toBe(false);
    resetLimits();
    asked = await askWithOneMoreAfter(await newContext(), newContext);
  }
  const { ana, bruno, caio, broker, owner, password, titles, secrets, first, second, waiting, page, departure, isErased } = asked;
  expect(isErased, "the copy of the agency was erased before the other property, in three accounts").toBe(false);

  const pageOfWhoLeft = async () => [
    (await call(bruno, "GET", `/departures/${departure}`)).body,
    (await call(bruno, "GET", `/departures/${departure}/requests`)).body,
  ];
  const before = await test.step("the routine erases nothing, and tells only who can answer", async () => {
    await routinesUntil(async () => (await waiting()).length > 0);
    expect(await waiting()).toMatchObject([{ contact_id: owner.id, customer_name: owner.name, departure_id: departure, broker_name: broker.name }]);
    for (const property of [first, second]) expect(await isEmptied(ana, property)).toBe(false);
    for (const secret of secrets) expect(linesWith([secret])).not.toEqual([]);
    expect(await noticesOf(ana)).toMatchObject([{ waits_in_departures: true }]);
    expect(await noticesOf(caio)).toEqual([]);
    expect((await call(caio, "GET", toConfirm)).status).toBe(403);
    return pageOfWhoLeft();
  });
  expect(JSON.stringify(before)).not.toContain(titles[1]);

  await test.step("the notice leads to the list, where both are read and confirmed", async () => {
    await page.goto("/clientes/avisos");
    await expect(page.getByRole("link", { name: "Ver em Quem saiu" })).toBeVisible();
    await expect.poll(async () => (await noticesOf(ana)).map(({ is_seen }) => is_seen)).toEqual([true]);
    await page.goto("/");
    await region(page, "Esperam por você em Quem saiu (1)").getByRole("link", { name: "Ver em Quem saiu" }).click();
    await expect(page).toHaveURL(`${webUrl}/configuracoes/membros/saidas`);
    const list = region(page, "Esperam a sua conferência");
    await list.getByRole("button", { name: new RegExp(`^Conferir: ${owner.name}, que saiu com ${broker.name}`) }).click();
    await confirmItems(page, [...titles], password);
    await expect(list).toHaveCount(0);
    expect(await waiting()).toEqual([]);
    expect(await pageOfWhoLeft()).toEqual(before);
    await page.goto("/");
    // She has no customer of her own: "Para hoje" leaves once that is known, and this one stays.
    await expect(region(page, "Comece pelo primeiro cliente")).toBeVisible();
    await expect(region(page, /^Esperam por você/)).toHaveCount(0);
  });

  await test.step("then the copy of the agency goes, with the two properties", async () => {
    await routinesUntil(async () => (await isEmptied(ana, first)) && (await isEmptied(ana, second)));
    expect(await waiting()).toEqual([]);
    expect(await noticesOf(ana)).toMatchObject([{ waits_in_departures: false }]);
    expect(linesWith(secrets)).toEqual([]);
  });
});
