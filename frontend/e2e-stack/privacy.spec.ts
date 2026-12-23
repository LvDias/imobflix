import { readFile } from "node:fs/promises";
import type { APIRequestContext, BrowserContext, Page } from "@playwright/test";
import { databaseDump, newCpf, webUrl } from "./stack";
import {
  address,
  auditRecords,
  call,
  expect,
  get,
  heading,
  joinAccount,
  newPhone,
  region,
  send,
  shownAccount,
  signUpOwner,
  test,
  type Schemas,
} from "./test";

type Contact = Schemas["ContactDto"];
type Deal = Schemas["DealDto"];
type Export = Schemas["ContactExportDto"];
type StoredFile = Schemas["ContactDocumentDto"];

const removed = "Pessoa removida";
const unique = () => newPhone().slice(3);
const formatDay = (day: string) => day.split("-").reverse().join("/");

/** The day in São Paulo, some years and days away from today. shortcut: wrong around 29 February, first in 2028. */
function day(years = 0, days = 0) {
  const [year, month, date] = new Intl.DateTimeFormat("sv-SE", { timeZone: "America/Sao_Paulo" })
    .format(new Date())
    .split("-")
    .map(Number);
  return new Date(Date.UTC(year + years, month - 1, date + days)).toISOString().slice(0, 10);
}

const register = (context: BrowserContext, name: string, data: object = {}) =>
  send<Contact>(context, "POST", "/contacts", { name, whatsapp: newPhone(), ...data });

const complete = () => ({ document: { type: "cpf", value: newCpf() }, rg: "1234567", ...address });

async function openDeal(context: BrowserContext, contactId: string, data: object = {}) {
  const { id } = await send<{ id: string }>(context, "POST", "/deals", {
    contact_id: contactId,
    intent: "buy",
    property_title: "Casa Inventada",
    value_cents: 30_000_000,
  });
  if (Object.keys(data).length > 0) await change(context, id, data);
  return id;
}

async function change(context: BrowserContext, id: string, data: object) {
  const { version } = await get<Deal>(context, `/deals/${id}`);
  await send(context, "PATCH", `/deals/${id}`, { version, ...data });
}

async function close(context: BrowserContext, id: string, closed_on: string) {
  const { version, property_title, value_cents } = await get<Deal>(context, `/deals/${id}`);
  const agreed = { property_title, sale_value_cents: value_cents, fee: { amount_cents: 900_000 } };
  await send(context, "POST", `/deals/${id}/close`, { version, closed_on, ...agreed });
}

const note = (context: BrowserContext, owner: { contact_id: string } | { deal_id: string }, text: string) =>
  send(context, "POST", "/activities", { ...owner, kind: "note", occurred_at: "2026-01-02T12:00:00Z", text });

async function upload(context: BrowserContext, owner: string, name: string) {
  const response = await context.request.post(`${webUrl}/api/contact-documents?kind=contract&${owner}`, {
    headers: { Origin: webUrl, ...(await shownAccount(context)), "X-File-Name": name, "Content-Type": "application/octet-stream" },
    data: Buffer.from(`%PDF-1.7 ${name}`),
  });
  expect(response.status()).toBe(201);
  return ((await response.json()) as { data: StoredFile }).data.id;
}

const fileAddress = async (context: BrowserContext, id: string) =>
  (await send<{ url: string }>(context, "POST", `/contact-documents/${id}/reveals`)).url;

/** What the storage answers to addresses signed for the browser: 404 means that the object is gone. */
const inStorage = (request: APIRequestContext, urls: string[]) =>
  Promise.all(urls.map(async (url) => (await request.get(url)).status()));

async function start(page: Page, contactId: string, action: string) {
  await page.goto(`/clientes/${contactId}`);
  await region(page, "Dados e privacidade").getByRole("button", { name: action, exact: true }).click();
  return page.getByRole("dialog");
}

async function erase(page: Page, { id, name }: Contact) {
  const sheet = await start(page, id, "Anonimizar");
  await sheet.getByRole("textbox").fill(name.toLowerCase());
  await sheet.getByRole("button", { name: "Anonimizar" }).click();
}

test("two records of one person become one, and the other tab lets go of the old one", async ({
  page,
  context,
  request,
}) => {
  await signUpOwner(context, "Ana");
  const bia = await register(context, "Bia Inventada", { profession: "Médica" });
  const cpf = newCpf();
  const other = await register(context, "Beatriz Inventada", {
    document: { type: "cpf", value: cpf },
    email: "beatriz@example.com",
    profession: "Arquiteta",
  });
  const deals = [await openDeal(context, bia.id), await openDeal(context, other.id)];
  await note(context, { contact_id: other.id }, "Prefere quintal");
  const members = await get<Schemas["MemberDto"][]>(context, "/members");
  const me = members.find(({ is_current_user }) => is_current_user)!;
  const followUp = { action: "Ligar para a Beatriz", due_on: day(0, 1), assignee_id: me.id, contact_id: other.id };
  await send(context, "POST", "/follow-ups", followUp);
  const file = await upload(context, `contact_id=${other.id}`, "contrato.pdf");

  const tab = await context.newPage();
  await tab.goto(`/clientes/${other.id}`);
  await expect(heading(tab, other.name)).toBeVisible();

  await test.step("the owner compares, chooses and confirms", async () => {
    const sheet = await start(page, bia.id, "Unir com outro cadastro");
    await sheet.getByRole("searchbox").fill("beatriz");
    await sheet.getByRole("button", { name: /^Beatriz/ }).click();
    await expect(sheet.getByRole("row", { name: /^E-mail beatriz@example\.com Vem do outro cadastro/ })).toBeVisible();
    await expect(sheet.getByRole("row", { name: /^Profissão Médica Será descartado: Arquiteta/ })).toBeVisible();
    await expect(sheet).not.toContainText(cpf);
    await sheet.getByRole("button", { name: "Unir cadastros" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Unir cadastros" }).click();
    await expect(page.getByText("Cadastros unidos.")).toBeVisible();
    await expect(page).toHaveURL(`/clientes/${bia.id}`);
    await expect(heading(tab, "Não encontramos este cliente")).toBeVisible();
    await expect(tab.locator("html")).not.toContainText(other.name);
  });

  await test.step("everything of both is in the one that stayed, whose own data did not change", async () => {
    const kept = await get<Contact>(context, `/contacts/${bia.id}`);
    expect(kept).toMatchObject({ name: bia.name, whatsapp: bia.whatsapp, profession: "Médica", email: "beatriz@example.com" });
    expect(kept.document?.ending).toBe(cpf.slice(-2));
    const found = await get<{ id: string }[]>(context, `/deals?contact_id=${bia.id}`);
    expect(found.map(({ id }) => id).toSorted()).toEqual(deals.toSorted());
    expect(JSON.stringify(await get(context, `/contacts/${bia.id}/timeline`))).toContain("Prefere quintal");
    expect(JSON.stringify(await get(context, `/follow-ups?contact_id=${bia.id}`))).toContain("Ligar para a Beatriz");
    const files = await get<StoredFile[]>(context, `/contact-documents?contact_id=${bia.id}`);
    expect(files.map(({ id }) => id)).toEqual([file]);
    expect(await inStorage(request, [await fileAddress(context, file)])).toEqual([200]);
    expect((await call(context, "GET", `/contacts/${other.id}`)).status).toBe(404);
  });
});

test("a merge is refused for two people, two sides of a deal or an old comparison, and changes nothing", async ({
  page,
  context,
}) => {
  await signUpOwner(context, "Ana");
  const [bia, caio] = [await register(context, "Bia Inventada", complete()), await register(context, "Caio Inventado", complete())];
  const davi = await register(context, "Davi Inventado");
  const deal = await openDeal(context, bia.id, {
    parties: [
      { contact_id: bia.id, role: "buyer" },
      { contact_id: davi.id, role: "seller" },
    ],
  });
  const merge = (other: Contact, version = bia.version) =>
    call<{ error: Schemas["MergeContactsErrorDetail"] }>(context, "POST", `/contacts/${bia.id}/merge`, {
      version,
      other_id: other.id,
      other_version: other.version,
    });

  expect(await merge(caio)).toMatchObject({ status: 422, body: { error: { field: "document" } } });
  expect(await merge(davi)).toMatchObject({ status: 422, body: { error: { code: "opposite_sides", deal: { id: deal } } } });
  expect(await merge(davi, bia.version - 1)).toMatchObject({ status: 409, body: { error: { code: "conflict" } } });
  for (const contact of [bia, caio, davi]) expect(await get<Contact>(context, `/contacts/${contact.id}`)).toEqual(contact);

  const sheet = await start(page, bia.id, "Unir com outro cadastro");
  await sheet.getByRole("searchbox").fill("caio");
  await sheet.getByRole("button", { name: /^Caio/ }).click();
  await expect(sheet.getByText(/É diferente no outro cadastro: .* Assim não dá para unir\./)).toBeVisible();
  await sheet.getByRole("button", { name: "Unir cadastros" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Unir cadastros" }).click();
  await expect(sheet.getByRole("alert")).toContainText("documentos são diferentes");
  await expect(page).toHaveURL(`/clientes/${bia.id}`);
});

test("the export brings everything of one person and nothing of the others", async ({ page, context, request }) => {
  await signUpOwner(context, "Ana");
  const cpf = newCpf();
  const bia = await register(context, "Bia Inventada", { ...complete(), document: { type: "cpf", value: cpf } });
  const old = await register(context, "Beatriz Inventada");
  const davi = await register(context, "Davi Inventado");
  await openDeal(context, bia.id, { description: "Só da Bia", fee: { amount_cents: 912_345 } });
  await openDeal(context, bia.id, {
    description: "Do Davi também",
    parties: [
      { contact_id: bia.id, role: "buyer" },
      { contact_id: davi.id, role: "co_buyer" },
    ],
  });
  await note(context, { contact_id: bia.id }, "Gosta de varanda");
  const file = await upload(context, `contact_id=${bia.id}`, "contrato.pdf");
  const { version } = await get<Contact>(context, `/contacts/${bia.id}`);
  await send(context, "POST", `/contacts/${bia.id}/merge`, { version, other_id: old.id, other_version: old.version });

  const exported: string[] = [];
  page.on("request", (request) => {
    if (request.url().endsWith("/exports")) exported.push(request.url());
  });
  const sheet = await start(page, bia.id, "Exportar dados");
  const waiting = page.waitForEvent("download");
  await sheet.getByRole("button", { name: "Baixar arquivo" }).click();
  const download = await waiting;
  expect(download.suggestedFilename()).toBe("dados-do-cliente.json");
  const text = await readFile(await download.path(), "utf8");
  const data = JSON.parse(text) as Export;
  expect(data.contact).toMatchObject({ name: bia.name, document: { type: "cpf", number: cpf }, rg: "1234567", ...address });
  expect(data.merged_contacts.map(({ name }) => name)).toEqual([old.name]);
  expect(data.activities).toContainEqual(expect.objectContaining({ text: "Gosta de varanda" }));
  expect(data.files.map(({ id }) => id)).toEqual([file]);
  expect(data.deals.map(({ has_other_people }) => has_other_people).toSorted()).toEqual([false, true]);
  expect(text).toContain("Só da Bia");
  for (const secret of [davi.name, davi.whatsapp, "Do Davi também", "912345"]) expect(text).not.toContain(secret);

  const opening = context.waitForEvent("page");
  await sheet.getByRole("button", { name: /^Abrir/ }).click();
  await (await opening).close();
  expect(await inStorage(request, [await fileAddress(context, file)])).toEqual([200]);
  const revealed = async (entity: string) =>
    (await auditRecords(context)).filter((record) => record.action === "revealed" && record.entity_id === entity);
  // The file was opened twice, on the screen and here. Each one is recorded, and opening is not exporting again.
  await expect.poll(async () => (await revealed(file)).length).toBe(2);
  const reveals = await revealed(bia.id);
  expect(reveals.map(({ changes }) => changes)).toEqual([{ field: "export" }]);
  expect(exported).toHaveLength(1);
  expect(JSON.stringify(reveals)).not.toContain(cpf);
});

test("an anonymized person leaves the screens, the other tabs, the database and the storage", async ({
  page,
  context,
  request,
}) => {
  await signUpOwner(context, "Ana");
  const mark = unique();
  const texts = ["Nota", "Descrição", "Comentário", "Tarefa", "Observação", "Ligar"].map((text) => `${text} ${mark}`);
  const [onContact, description, onDeal, task, notes, action] = texts;
  const data = { ...complete(), street: `Rua ${mark}`, email: `bia.${mark}@example.com`, notes };
  const bia = await register(context, `Bia Inventada ${mark}`, data);
  const old = await register(context, `Beatriz Inventada ${mark}`, { email: `beatriz.${mark}@example.com` });
  const davi = await register(context, "Davi Inventado");

  const own = await openDeal(context, bia.id, { description });
  await note(context, { deal_id: own }, onDeal);
  await send(context, "POST", `/deals/${own}/checklist`, { text: task });
  const shared = await openDeal(context, bia.id, {
    description: "Fica no negócio do Davi",
    parties: [
      { contact_id: bia.id, role: "buyer" },
      { contact_id: davi.id, role: "co_buyer" },
    ],
  });
  await note(context, { contact_id: bia.id }, onContact);
  const [me] = await get<Schemas["MemberDto"][]>(context, "/members");
  await send(context, "POST", "/follow-ups", { action, due_on: day(0, 1), assignee_id: me.id, contact_id: bia.id });
  const erased = [
    await upload(context, `contact_id=${bia.id}`, `rg-${mark}.pdf`),
    await upload(context, `contact_id=${old.id}`, `cpf-${mark}.pdf`),
    await upload(context, `deal_id=${own}`, `contrato-${mark}.pdf`),
  ];
  const kept = [await upload(context, `deal_id=${shared}`, "proposta.pdf")];
  const { version } = await get<Contact>(context, `/contacts/${bia.id}`);
  await send(context, "POST", `/contacts/${bia.id}/merge`, { version, other_id: old.id, other_version: old.version });
  // Exactly five years ago is the first day it is allowed.
  await close(context, own, day(-5));
  const secrets = [mark, bia.whatsapp.slice(-9), old.whatsapp.slice(-9)];
  const before = databaseDump();
  for (const secret of secrets) expect(before).toContain(secret);

  const commissions = await context.newPage();
  await expect(async () => {
    await commissions.goto("/financeiro/comissoes");
    await expect(commissions.getByText(bia.name).first()).toBeVisible({ timeout: 3_000 });
  }).toPass({ timeout: 45_000 });
  const record = await context.newPage();
  await record.goto(`/clientes/${bia.id}`);
  await expect(heading(record, bia.name)).toBeVisible();

  await page.goto(`/negocios/${own}`);
  await expect(page.getByText(bia.name).filter({ visible: true }).first()).toBeVisible();
  const sheet = await start(page, bia.id, "Anonimizar");
  await expect(sheet.getByText("Nestes negócios há outra pessoa.")).toBeVisible();
  await expect(sheet.getByRole("list", { name: /^Nestes negócios/ }).getByRole("listitem")).toHaveCount(1);
  await sheet.getByRole("textbox").fill("Outra Pessoa");
  await sheet.getByRole("button", { name: "Anonimizar" }).click();
  await expect(sheet.getByText("O nome não confere.")).toBeVisible();
  const erasedUrls = await Promise.all(erased.map((id) => fileAddress(context, id)));
  const keptUrls = await Promise.all(kept.map((id) => fileAddress(context, id)));
  expect(await inStorage(request, [...erasedUrls, ...keptUrls])).toEqual([200, 200, 200, 200]);
  await sheet.getByRole("textbox").fill(bia.name.toLowerCase());
  await sheet.getByRole("button", { name: "Anonimizar" }).click();
  await expect(page.getByText("Dados apagados.")).toBeVisible();

  await test.step("the files left the storage, and only the one of the shared deal stayed", async () => {
    // The same signed addresses that opened the files a moment ago.
    expect(await inStorage(request, erasedUrls)).toEqual([404, 404, 404]);
    expect(await inStorage(request, keptUrls)).toEqual([200]);
    for (const id of erased) expect((await call(context, "POST", `/contact-documents/${id}/reveals`)).status).toBe(404);
  });

  await test.step("no tab shows the person, not even the commissions", async () => {
    await expect(page).toHaveURL("/clientes");
    await expect(page.getByRole("link", { name: davi.name })).toBeVisible();
    await expect(heading(record, removed)).toBeVisible();
    await expect(record.getByText(`Os dados foram apagados a pedido, em ${formatDay(day())}.`)).toBeVisible();
    // The commissions name the deal only by the property, without the person.
    await expect(commissions.getByRole("main")).not.toContainText(mark);
    await expect(commissions.getByRole("link", { name: "Casa Inventada", exact: true })).toBeVisible();
    for (const tab of [page, record, commissions]) expect(await tab.content()).not.toContain(mark);
    // The page of the person is out of the history: back is the deal seen before it.
    await page.goBack();
    await expect(page).toHaveURL(`/negocios/${own}`);
    await expect(page.getByText(removed).filter({ visible: true }).first()).toBeVisible();
    expect(await page.content()).not.toContain(mark);
  });

  await test.step("the deals go on without the person, and only the texts of the shared one stay", async () => {
    const [alone, both] = [await get<Deal>(context, `/deals/${own}`), await get<Deal>(context, `/deals/${shared}`)];
    expect(alone).toMatchObject({ value_cents: 30_000_000, closed_on: day(-5), property_title: "Casa Inventada" });
    expect(alone.description ?? null).toBeNull();
    expect(alone.parties.map(({ name }) => name)).toEqual([removed]);
    expect(both.description).toBe("Fica no negócio do Davi");
    expect(both.parties.map(({ name }) => name).toSorted()).toEqual([davi.name, removed]);
    const list = await get<Schemas["CommissionDto"][]>(context, "/finance/commissions?view=to_review");
    expect(list.map(({ deal, fee }) => [deal.id, deal.buyer_name, fee])).toEqual([[own, null, 900_000]]);
    expect((await call(context, "GET", `/contacts/${old.id}`)).status).toBe(404);
    expect((await call(context, "POST", `/contacts/${bia.id}/exports`)).status).toBe(404);
  });

  await test.step("nothing personal is left in the record or in the database", async () => {
    const gone = [...Object.keys(address), "document", "rg", "rg_issuer", "email", "notes"];
    const left = Object.entries(await get<Contact>(context, `/contacts/${bia.id}`));
    expect(left.filter(([field, value]) => gone.includes(field) && value !== null)).toEqual([]);
    const after = databaseDump();
    expect(after).toContain(bia.id);
    const lines = after.split("\n").filter((line) => secrets.some((secret) => line.includes(secret)));
    expect(lines.map((line) => line.slice(0, 200))).toEqual([]);
  });
});

test("the data of a closed deal is kept for five years, also after it is reopened", async ({ page, context, request }) => {
  await signUpOwner(context, "Ana");
  const bia = await register(context, "Bia Inventada", complete());
  const deal = await openDeal(context, bia.id);
  const file = await upload(context, `contact_id=${bia.id}`, "contrato.pdf");
  const closedOn = day(-5, 1);
  await close(context, deal, closedOn);
  const before = await get<Contact>(context, `/contacts/${bia.id}`);
  const ask = (name = bia.name) => call(context, "POST", `/contacts/${bia.id}/anonymize`, { name });

  expect(await ask()).toMatchObject({
    status: 409,
    body: { error: { code: "retention_period", closed_on: closedOn, allowed_on: day(0, 1) } },
  });
  await erase(page, bia);
  const sheet = page.getByRole("dialog");
  await expect(sheet.getByRole("heading", { name: "Ainda não é possível anonimizar" })).toBeFocused();
  await expect(sheet).toContainText(
    `negócio fechado em ${formatDay(closedOn)}. Precisamos guardar estes dados até ${formatDay(day(0, 1))}.`,
  );
  await sheet.getByRole("button", { name: "Entendi" }).click();

  const { version } = await get<Deal>(context, `/deals/${deal}`);
  const stages = await get<Schemas["StageDto"][]>(context, "/stages");
  const stage_id = stages.find(({ kind }) => kind === "new")!.id;
  await send(context, "POST", `/deals/${deal}/reopen`, { version, stage_id, reason: "Faltou um documento" });
  // Without a close date, the five years count from the day the closing was registered.
  expect(await ask()).toMatchObject({
    status: 409,
    body: { error: { code: "retention_period", closed_on: day(), allowed_on: day(5) } },
  });
  expect(await get<Contact>(context, `/contacts/${bia.id}`)).toEqual(before);
  expect(await inStorage(request, [await fileAddress(context, file)])).toEqual([200]);
});

test("an admin merges, exports and anonymizes too", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const [bia, old] = [await register(context, "Bia Inventada"), await register(context, "Beatriz Inventada")];
  const admin = await newContext();
  await joinAccount(context, admin, "Dora", "admin");
  await send(admin, "POST", `/contacts/${bia.id}/merge`, { version: bia.version, other_id: old.id, other_version: old.version });
  const { merged_contacts } = await send<Export>(admin, "POST", `/contacts/${bia.id}/exports`);
  expect(merged_contacts.map(({ name }) => name)).toEqual([old.name]);
  expect((await call(admin, "POST", `/contacts/${bia.id}/anonymize`, { name: bia.name })).status).toBe(204);
  expect((await get<Contact>(context, `/contacts/${bia.id}`)).name).toBe(removed);
});
