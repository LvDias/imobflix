import type { Page } from "@playwright/test";
import { cpf, handOver, read, register, team, type Member } from "./agency";
import { databaseDump, newCpf } from "./stack";
import {
  address,
  button,
  call,
  expect,
  get,
  heading,
  inviteAndAccept,
  newPhone,
  region,
  send,
  signUpAgency,
  test,
  watchFor,
  type Schemas,
} from "./test";

type Notice = Schemas["OwnerNoticeDto"];
type Deal = Schemas["DealDto"];

test.describe.configure({ timeout: 180_000 });

const today = new Intl.DateTimeFormat("en-CA", { timeZone: "America/Sao_Paulo" }).format(new Date());
const noLongerSeen = "Cliente que você não atende mais";
const theWarning = /^Os valores anteriores somem se o cliente/;

const noticesOf = ({ context }: Member) => get<Notice[]>(context, "/owner-notices?per_page=100");
const unseenBy = async ({ context }: Member) =>
  (await call<Schemas["OwnerNoticeListResponse"]>(context, "GET", "/owner-notices?unseen=true")).body.meta.total;

/** How many notices about the customer still keep an encrypted old contact, whatever the API shows. */
const keptInDatabase = (contactId: string) =>
  databaseDump().split("\n").filter((line) => /INSERT INTO customers\.owner_notices /.test(line) && line.includes(contactId) && line.includes("'\\x")).length;

async function edit(member: Member, id: string, data: object) {
  const { version } = await read(member, id);
  await send(member.context, "PATCH", `/contacts/${id}`, { version, ...data });
}

async function onDeal(member: Member, id: string, action: "" | "/place" | "/lose" | "/close" | "/reopen", data: object) {
  const { version } = await get<Deal>(member.context, `/deals/${id}`);
  await send(member.context, action ? "POST" : "PATCH", `/deals/${id}${action}`, { version, ...data });
}

async function ask(member: Member, id: string) {
  const path = `/contacts/${id}/ownership-requests`;
  return (await send<{ id: string }>(member.context, "POST", path, { reason: null })).id;
}

const items = (page: Page) => page.getByRole("main").getByRole("listitem");
/** The titles of the notices, in the order of the page, with "Novo" when it is there. */
const titles = async (page: Page) =>
  (await items(page).locator("p:first-child").allInnerTexts()).map((text) => text.replace(/\s+/g, " ").trim());
const previous = (page: Page, label: string) =>
  items(page).getByRole("term").filter({ hasText: `${label}:` }).locator("xpath=following-sibling::dd");
const digits = (text: string) => text.replace(/\D/g, "");

test("who brought a customer is told what others did to it, and keeps the contact that was replaced", async ({
  context,
  newContext,
}) => {
  const { ana, davi, bruno, caio } = await team(context, newContext);
  const email = "bia.antiga@example.com";
  const bia = await register(bruno, "Bia Inventada", { email });
  const repeated = await register(bruno, "Bia Repetida");
  const house = await register(bruno, "Cliente da Casa", { ownership: "agency" });
  await edit(bruno, bia.id, { profession: "Arquiteta" });
  await edit(ana, house.id, { profession: "Arquiteta" });
  expect(await noticesOf(bruno)).toEqual([]);

  await edit(ana, bia.id, { name: "Bia Trocada", whatsapp: newPhone(), email: "bia.nova@example.com" });
  expect((await handOver(davi, bia.id, caio)).status).toBe(200);
  await edit(caio, bia.id, { notes: "Prefere andar alto" });
  await send(ana.context, "POST", `/contacts/${bia.id}/exports`);
  const { version } = await read(ana, bia.id);
  const other = { other_id: repeated.id, other_version: repeated.version };
  await send(ana.context, "POST", `/contacts/${bia.id}/merge`, { version, ...other });

  const told = await noticesOf(bruno);
  expect(told.map(({ kind, actor_id }) => [kind, actor_id])).toEqual([
    ["contact_merged", ana.id],
    ["contact_exported", ana.id],
    ["contact_edited", caio.id],
    ["contact_assigned", davi.id],
    ["contact_edited", ana.id],
  ]);
  for (const member of [ana, davi, caio]) {
    expect(await noticesOf(member), member.name).toEqual([]);
    // An id of somebody else is ignored.
    expect((await call(member.context, "POST", "/owner-notices/seen", { ids: told.map(({ id }) => id) })).status).toBe(204);
  }
  expect(await unseenBy(bruno)).toBe(5);

  await test.step("who attends the customer now reads in the history who did it, and no value", async () => {
    const history = JSON.stringify(await get(caio.context, `/contacts/${bia.id}/timeline`));
    for (const kind of ["contact_edited", "contact_assigned", "contact_merged"]) expect(history).toContain(kind);
    for (const value of [email, bia.whatsapp, "Bia Inventada", repeated.whatsapp]) expect(history).not.toContain(value);
  });

  const page = await bruno.context.newPage();
  await test.step("Início and Clientes count them, and mark nothing", async () => {
    await page.goto("/");
    const block = region(page, "Avisos novos (5)");
    await expect(block.getByRole("listitem")).toHaveCount(5);
    for (const value of [email, "Bia Inventada", "Bia Repetida"]) await expect(block).not.toContainText(value);
    await page.goto("/clientes");
    await expect(page.getByRole("link", { name: "Avisos sobre os seus clientes, 5 novos" })).toBeVisible();
    expect(await unseenBy(bruno)).toBe(5);
  });

  const expected = [
    "Outro cadastro unido a este",
    "Dados do cliente exportados",
    "Cadastro alterado: anotações",
    "Responsável pelo cliente alterado",
    "Cadastro alterado: e-mail, nome, WhatsApp",
  ];
  await test.step("the page tells each one, with the contact that was replaced, and marks them", async () => {
    await page.getByRole("link", { name: "Avisos sobre os seus clientes, 5 novos" }).click();
    await expect(heading(page, "Avisos sobre os seus clientes")).toBeVisible();
    await expect(items(page)).toHaveCount(5);
    expect(await titles(page)).toEqual(expected.map((title) => `Novo ${title}`));
    for (const [index, who] of [ana, ana, caio, davi, ana].entries()) await expect(items(page).nth(index)).toContainText(who.name);
    await expect(items(page).getByRole("link", { name: "Bia Trocada" })).toHaveCount(5);
    await expect(page.getByText(theWarning)).toBeVisible();
    await expect(previous(page, "Nome anterior")).toHaveText("Bia Inventada");
    await expect(previous(page, "E-mail anterior")).toHaveText(email);
    await expect(previous(page, "Nome que ficou de fora")).toHaveText("Bia Repetida");
    expect(digits(await previous(page, "WhatsApp anterior").innerText()).slice(-11)).toBe(digits(bia.whatsapp).slice(-11));
    expect(digits(await previous(page, "WhatsApp que ficou de fora").innerText()).slice(-11)).toBe(digits(repeated.whatsapp).slice(-11));

    await expect.poll(() => unseenBy(bruno)).toBe(0);
    await expect(page.getByRole("navigation", { name: "Pedidos e avisos" }).getByRole("link", { name: "Avisos", exact: true })).toBeVisible();
    // "Novo" stays while the person reads, and is gone on the next visit.
    expect(await titles(page)).toEqual(expected.map((title) => `Novo ${title}`));
    await page.reload();
    await expect(items(page)).toHaveCount(5);
    expect(await titles(page)).toEqual(expected);
    await page.goto("/", { waitUntil: "networkidle" });
    await expect(page.getByText(/Avisos novos/)).toHaveCount(0);
  });

  await test.step("anonymizing erases what was kept", async () => {
    expect(keptInDatabase(bia.id)).toBe(2);
    await send(ana.context, "POST", `/contacts/${bia.id}/anonymize`, { name: "Bia Trocada" });
    expect(keptInDatabase(bia.id)).toBe(0);
    const left = JSON.stringify(await noticesOf(bruno));
    for (const value of [email, bia.whatsapp, repeated.whatsapp, "Bia"]) expect(left).not.toContain(value);
    await page.goto("/clientes/avisos");
    await expect(items(page).first()).toBeVisible();
    await expect(items(page).getByRole("term")).toHaveCount(0);
    await expect(page.getByText(theWarning)).toHaveCount(0);
    await expect(page.getByRole("main")).not.toContainText("Bia");
  });
});

test("who brought the customer is told of its deal, and out of it only what happened", async ({ context, newContext }) => {
  const { ana, davi, bruno, caio } = await team(context, newContext);
  const bia = await register(bruno, "Bia Inventada", { ...cpf(newCpf()), rg: "1234567", ...address });
  const { id } = await send<{ id: string }>(bruno.context, "POST", "/deals", {
    contact_id: bia.id,
    intent: "buy",
    property_title: "Casa Azul",
    value_cents: 30_000_000,
  });
  const stages = await get<Schemas["StageDto"][]>(ana.context, "/stages");
  await onDeal(bruno, id, "", { description: "Só minha" });
  await onDeal(ana, id, "", { property_title: "Casa Verde", value_cents: 31_000_000 });
  await onDeal(ana, id, "/place", { stage_id: stages[1].id, place: "first" });
  await onDeal(ana, id, "/lose", { reason: "price" });
  await onDeal(ana, id, "/place", { stage_id: stages[1].id, place: "first" });
  await onDeal(ana, id, "/close", {
    property_title: "Casa Verde",
    sale_value_cents: 31_000_000,
    fee: { amount_cents: 900_000 },
    closed_on: today,
  });
  const page = await bruno.context.newPage();
  await page.goto("/clientes/avisos");
  await expect(items(page)).toHaveCount(6);
  const expected = [
    // The fee agreed on closing is an edit too.
    "Negócio alterado: honorários",
    "Negócio fechado",
    "Negócio mudou de etapa",
    "Negócio perdido",
    "Negócio mudou de etapa",
    "Negócio alterado: título do imóvel, valor",
  ];
  expect(await titles(page)).toEqual(expected.map((title) => `Novo ${title}`));
  await expect(items(page).getByRole("link", { name: /Casa Verde/ })).toHaveCount(6);

  await onDeal(ana, id, "/reopen", { reason: "De novo", stage_id: stages[1].id });
  await onDeal(ana, id, "", { assignee_ids: [caio.id], property_title: "Casa Secreta" });
  await onDeal(ana, id, "/lose", { reason: "price" });
  await page.reload();
  await expect(items(page)).toHaveCount(9);
  expect((await titles(page)).slice(0, 3)).toEqual(["Novo Negócio perdido", "Novo Negócio alterado", "Novo Negócio reaberto"]);
  await expect(items(page).getByText("Negócio que você não acompanha mais")).toHaveCount(9);
  await expect(items(page).nth(1)).toContainText("Você não é mais responsável por este negócio.");
  await expect(page.getByText("Você não é mais responsável por este negócio.")).toHaveCount(1);
  await expect(items(page).getByRole("link", { name: "Bia Inventada" })).toHaveCount(9);
  const told = JSON.stringify(await noticesOf(bruno));
  for (const hidden of ["Casa", id, "property_title"]) expect(told).not.toContain(hidden);
  expect((await call(bruno.context, "GET", `/deals/${id}`)).status).toBe(404);
  // Ana did it all, so only Davi shows that an admin is not told.
  for (const member of [ana, davi, caio]) expect(await noticesOf(member), member.name).toEqual([]);
});

test("after the customer goes to the agency, no notice shows it or its old contact, not even with Voltar", async ({
  context,
  newContext,
}) => {
  const { ana, bruno, caio } = await team(context, newContext);
  const email = "bia.antiga@example.com";
  const { id } = await register(bruno, "Bia Inventada", { email });
  await edit(ana, id, { email: "bia.nova@example.com" });
  expect((await handOver(ana, id, caio)).status).toBe(200);
  await ask(ana, id);

  const page = await bruno.context.newPage();
  const emailWasSeen = await watchFor(page, email);
  await page.goto("/clientes/avisos");
  await expect(items(page)).toHaveCount(3);
  await expect(previous(page, "E-mail anterior")).toHaveText(email);
  await items(page).first().getByRole("link", { name: "Bia Inventada" }).click();
  await expect(page).toHaveURL(`/clientes/${id}#atendimento`);
  await button(page, "Aceitar").click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Aceitar pedido" }).click();
  await expect(page).toHaveURL(/\/clientes$/);
  await expect(page.getByText(/^Pedido aceito\. O cliente agora é da imobiliária/)).toBeVisible();
  expect(await emailWasSeen()).toBe(true);

  await page.goBack();
  await expect(heading(page, "Avisos sobre os seus clientes")).toBeVisible();
  await expect(items(page).getByText(noLongerSeen)).toHaveCount(3);
  await expect(page.getByRole("main")).not.toContainText("Bia Inventada");
  await expect(items(page).getByRole("link")).toHaveCount(0);
  expect(await titles(page)).toContain("Cadastro alterado");
  expect(await emailWasSeen()).toBe(false);
  const told = await noticesOf(bruno);
  expect(told.map(({ about }) => about ?? null)).toEqual([null, null, null]);
  // Ana asked, but only the broker of a request is told of it.
  for (const member of [ana, caio]) expect(await noticesOf(member)).toEqual([]);
});

test("the replaced contact is erased with the acceptance, also for a broker who stays in charge", async ({
  context,
  newContext,
}) => {
  const { ana, bruno } = await team(context, newContext);
  const email = "bia.antiga@example.com";
  const { id, whatsapp } = await register(bruno, "Bia Inventada", { email });
  await edit(ana, id, { email: "bia.nova@example.com", whatsapp: newPhone() });
  const request = await ask(ana, id);
  const page = await bruno.context.newPage();
  await page.goto("/clientes/avisos");
  await expect(previous(page, "E-mail anterior")).toHaveText(email);
  await expect(previous(page, "WhatsApp anterior")).toHaveCount(1);

  const { version } = await read(bruno, id);
  await send(bruno.context, "POST", `/ownership-requests/${request}/accept`, { version });
  await page.reload();
  // The notices are still read, with the customer: only the old contact is gone.
  await expect(items(page).getByRole("link", { name: "Bia Inventada" })).toHaveCount(2);
  await expect(items(page).getByText("Cadastro alterado: e-mail, WhatsApp")).toBeVisible();
  await expect(items(page).getByRole("term")).toHaveCount(0);
  await expect(page.getByText(theWarning)).toHaveCount(0);
  const told = JSON.stringify(await noticesOf(bruno));
  for (const old of [email, whatsapp]) expect(told).not.toContain(old);
});

test("the broker of a request is told of its steps, and a request that ended by itself names nobody", async ({
  context,
  newContext,
}) => {
  const { ana, davi, bruno, caio } = await team(context, newContext);
  const { id } = await register(bruno, "Cliente da Casa", { ownership: "agency" });
  const asked = await ask(ana, id);
  await send(ana.context, "POST", `/ownership-requests/${asked}/cancel`);
  const own = await ask(bruno, id);
  await send(davi.context, "POST", `/ownership-requests/${own}/refuse`);
  await ask(bruno, id);
  expect((await handOver(ana, id, caio)).status).toBe(200);

  expect((await noticesOf(bruno)).map(({ kind, actor_id }) => [kind, actor_id ?? null])).toEqual([
    ["request_cancelled", null],
    ["request_refused", davi.id],
    ["request_cancelled", ana.id],
    ["request_opened", ana.id],
  ]);
  for (const member of [ana, davi, caio]) expect(await noticesOf(member), member.name).toEqual([]);
  const page = await bruno.context.newPage();
  await page.goto("/clientes/avisos");
  await expect(items(page)).toHaveCount(4);
  const [first, ...others] = await items(page).allInnerTexts();
  expect(first).toContain("Sistema ·");
  for (const name of [ana, davi, bruno, caio].map(({ name }) => name)) expect(first).not.toContain(name);
  for (const text of others) expect(text).not.toContain("Sistema");
  // Whose customer it is now is not told.
  await expect(items(page).getByText(noLongerSeen)).toHaveCount(4);
  await expect(page.getByRole("main")).not.toContainText("Cliente da Casa");

  const accepted = await register(bruno, "Outro da Casa", { ownership: "agency" });
  const request = await ask(bruno, accepted.id);
  await send(davi.context, "POST", `/ownership-requests/${request}/accept`, { version: accepted.version });
  const [last] = await noticesOf(bruno);
  expect([last.kind, last.actor_id, last.about?.contact_id]).toEqual(["request_accepted", davi.id, accepted.id]);
  await page.reload();
  await expect(items(page).first()).toContainText("Pedido para mudar quem trouxe o cliente: aceito");
  await expect(items(page).first()).toContainText(davi.name);
  for (const member of [ana, davi, caio]) expect(await noticesOf(member), member.name).toEqual([]);
});

test("twenty notices per page, and only the ones on the screen are marked", async ({ context, newContext }) => {
  const { ana, bruno } = await team(context, newContext);
  const { id } = await register(bruno, "Bia Inventada");
  for (let count = 1; count <= 21; count++) await edit(ana, id, { notes: `Anotação ${count}` });
  const page = await bruno.context.newPage();
  await page.goto("/clientes/avisos");
  await expect(items(page).filter({ hasText: "Novo" })).toHaveCount(20);
  await expect.poll(() => unseenBy(bruno)).toBe(1);
  await page.goto("/clientes/avisos?pagina=2");
  await expect(items(page).filter({ hasText: "Cadastro alterado: anotações" })).toHaveCount(1);
  await expect.poll(() => unseenBy(bruno)).toBe(0);
});

test("the link of the e-mail opens its account only after asking, and marks nothing that was not read", async ({
  context,
  newContext,
}) => {
  const { ana, bruno } = await team(context, newContext);
  const elisa = await newContext();
  const second = await signUpAgency(elisa, "Elisa");
  const { email, workspace: first } = await get<Schemas["CurrentUserDto"]>(bruno.context, "/me");
  await inviteAndAccept(elisa, bruno.context, email, "broker");
  const { id: linked } = (await get<Schemas["CurrentUserDto"]>(bruno.context, "/me")).workspaces!.find(({ name }) => name === second.account)!;
  const open = (workspace_id: string) => send(bruno.context, "PUT", "/active-workspace", { workspace_id });

  const here = await register(bruno, "Bia da Primeira");
  await edit(ana, here.id, { profession: "Arquiteta" });
  await open(linked);
  const there = await register(bruno, "Beto da Segunda");
  await edit({ context: elisa, id: "", name: "" }, there.id, { profession: "Arquiteto" });
  await open(first!.id);

  const page = await bruno.context.newPage();
  const marked: string[] = [];
  page.on("request", (request) => {
    if (request.url().endsWith("/api/owner-notices/seen")) marked.push(request.postData() ?? "");
  });
  await page.goto(`/clientes/avisos?conta=${linked}`);
  const question = page.getByRole("alertdialog", { name: `Abrir a conta ${second.account}?` });
  await expect(question).toBeVisible();
  // The list is there, hidden from the roles by the question, and nobody read it.
  await expect(page.locator("main li")).toContainText(["Bia da Primeira"]);
  await page.waitForTimeout(2_000);
  expect(marked).toEqual([]);
  expect(await unseenBy(bruno)).toBe(1);
  await question.getByRole("button", { name: "Abrir a conta" }).click();
  await expect(items(page).getByRole("link", { name: "Beto da Segunda" })).toBeVisible();
  await expect(page).toHaveURL(/\/clientes\/avisos$/);
  await expect(page.getByRole("main")).not.toContainText("Bia da Primeira");
  await expect.poll(() => unseenBy(bruno)).toBe(0);
  await open(first!.id);
  expect(await unseenBy(bruno)).toBe(1);

  await page.goto(`/clientes/avisos?conta=${linked}`);
  await question.getByRole("button", { name: "Ficar na conta atual" }).click();
  await expect(items(page).getByRole("link", { name: "Bia da Primeira" })).toBeVisible();
  await expect.poll(() => unseenBy(bruno)).toBe(0);
});
