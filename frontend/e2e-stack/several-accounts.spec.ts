import { randomUUID } from "node:crypto";
import type { BrowserContext, Page } from "@playwright/test";
import openapi from "../openapi.json" with { type: "json" };
import { photosOf } from "./files";
import { createBook, createEntry } from "./finance";
import { agencyApiUrl, databaseDump, emailLink, newCnpj, newCpf, takeMail, webUrl } from "./stack";
import {
  auditRecords,
  button,
  call,
  expect,
  get,
  heading,
  joinAccount,
  newPerson,
  newPhone,
  postAgency,
  send,
  shownAccount,
  signIn,
  signUpAgency,
  signUpOwner,
  test,
  type Schemas,
} from "./test";

type Me = Schemas["CurrentUserDto"];
type Failure = Schemas["ErrorBody"];

const today = new Intl.DateTimeFormat("en-CA", { timeZone: "America/Sao_Paulo" }).format(new Date());
// Of the rentals: the same in every account, so it tells none from the other.
const thisMonth = today.slice(0, 7);
const invited = "Você recebeu um convite no Imobflix";
const me = (context: BrowserContext) => get<Me>(context, "/me");
const activeId = async (context: BrowserContext) => (await me(context)).workspace?.id;
const accountNames = async (context: BrowserContext) => (await me(context)).workspaces!.map(({ name }) => name).toSorted();
const open = (context: BrowserContext, id: string) => send(context, "PUT", "/active-workspace", { workspace_id: id });
const postIndividual = (context: BrowserContext, document: string) =>
  call<Failure>(context, "POST", "/workspaces", { name: "Conta Inventada", document_type: "cpf", document });

const switcher = (page: Page) => button(page, /^Conta ativa: /);
const inList = (page: Page, name: string) =>
  page.getByRole("list", { name: "Suas contas" }).getByRole("button", { name: new RegExp(`^${name} `) });
const both = (page: Page) => page.getByRole("definition");
const stopped = (page: Page) => page.getByRole("alert").filter({ hasText: "A conta ativa mudou em outra aba." });

/** Comes back to a tab, which reads the person again. */
async function comeBack(page: Page) {
  const read = page.waitForResponse("**/api/me");
  await page.evaluate(() => void window.dispatchEvent(new Event("focus")));
  await read;
}

/** The lines of the database that have the two texts. */
const together = (one: string, other: string) =>
  databaseDump().split("\n").filter((line) => line.includes(one) && line.includes(other));

test("an assistant opens an individual account and stays in the current one until switching", async ({
  context,
  newContext,
}) => {
  const ana = await signUpOwner(context, "Ana");
  const bia = await newContext();
  const person = await joinAccount(context, bia, "Bia", "assistant");
  const current = (await activeId(bia))!;
  const [page, otherTab] = [await bia.newPage(), await bia.newPage()];
  await otherTab.goto("/clientes");
  await expect(switcher(otherTab)).toHaveAccessibleName(`Conta ativa: ${ana.account}, Conta individual. Ver suas contas`);
  const recorded = async () => (await auditRecords(context)).map(({ entity }) => entity);
  await expect.poll(recorded).toEqual(expect.arrayContaining(["member", "subscription"]));
  const seenByAna = async () => [await get(context, "/members"), await get(context, "/invitations"), await auditRecords(context)];
  const before = await seenByAna();

  await page.goto("/criar-conta?tipo=imobiliaria");
  await expect(page).toHaveURL("/");
  await switcher(page).click();
  const sheet = page.getByRole("dialog", { name: "Suas contas" });
  await expect(sheet.getByRole("button", { name: /^Criar / })).toHaveText(["Criar conta individual"]);
  await sheet.getByRole("button", { name: "Criar conta individual" }).click();
  await expect(page.getByLabel("Nome da conta")).toHaveValue(person.name);
  const lateForm = await bia.newPage();
  await lateForm.goto("/criar-conta?tipo=individual");
  await expect(lateForm.getByLabel("Nome da conta")).toHaveValue(person.name);
  await page.getByLabel("Nome da conta").fill(person.account);
  await page.getByLabel("CPF", { exact: true }).fill(ana.cpf);
  await button(page, "Criar conta individual").click();
  await expect(page.getByText(/^Não foi possível usar este documento\./)).toBeVisible();
  await expect(page.getByLabel("Nome da conta")).toHaveValue(person.account);
  await page.getByLabel("CPF", { exact: true }).fill(person.cpf);
  await button(page, "Criar conta individual").click();
  await expect(heading(page, "A conta está pronta")).toBeFocused();
  await expect(both(page)).toHaveText([
    `${person.account} Conta individual · Titular`,
    `${ana.account} Conta individual · Assistente`,
  ]);
  expect(await activeId(bia)).toBe(current);
  await comeBack(otherTab);
  await expect(switcher(otherTab)).toHaveAccessibleName(`Conta ativa: ${ana.account}, Conta individual. Trocar de conta`);
  await expect(stopped(otherTab)).toHaveCount(0);

  const created = (await me(bia)).workspaces!.find(({ name }) => name === person.account)!;
  // Something of the account of Ana, done later: once it is in the audit, what came before would be too.
  const guest = await send<{ id: string }>(context, "POST", "/invitations", { email: newPerson("Convidada").email, role: "assistant" });
  await expect.poll(async () => (await auditRecords(context)).map(({ entity_id }) => entity_id)).toContain(guest.id);
  const [members, invitations, audit] = await seenByAna();
  expect(members).toEqual(before[0]);
  expect((invitations as { id: string }[]).map(({ id }) => id)).toEqual([guest.id]);
  expect((audit as { entity_id: string }[]).filter(({ entity_id }) => entity_id !== guest.id)).toEqual(before[2]);
  expect(together(current, created.id)).toEqual([]);

  // The form was open before the account was created.
  await lateForm.getByLabel("CPF", { exact: true }).fill(newCpf());
  await button(lateForm, "Criar conta individual").click();
  await expect(lateForm.getByText("Você já é titular de uma conta individual. Cada pessoa pode ter só uma.")).toBeVisible();

  await button(page, "Abrir a conta").click();
  await expect(page).toHaveURL("/");
  await expect(switcher(page)).toHaveAccessibleName(`Conta ativa: ${person.account}, Conta individual. Trocar de conta`);
  await expect(stopped(otherTab)).toBeVisible();
  expect(await activeId(bia)).toBe(created.id);
  await switcher(page).click();
  await expect(inList(page, ana.account)).toBeVisible();
  await expect(button(page, /^Criar /)).toHaveCount(0);

  const refused = [await postIndividual(bia, newCpf()), await postIndividual(bia, ana.cpf)];
  expect([refused[0].status, refused[0].body.error.code]).toEqual([409, "conflict"]);
  expect(refused[1]).toEqual(refused[0]);
  const { status, body } = await call<{ data: { id: string } }>(bia, "POST", "/workspaces", {
    name: "Outro nome",
    document_type: "cpf",
    document: person.cpf,
  });
  expect([status, body.data.id]).toEqual([201, created.id]);
  expect(await accountNames(bia)).toEqual([ana.account, person.account].toSorted());
});

test("with agencies on, one is created once, and the fourth of the day is refused", async ({ page, context, newContext }) => {
  const ana = await signUpOwner(context, "Ana");
  const bruno = await newContext();
  const [taken, ownCnpj] = [newCnpj(), newCnpj()];
  expect((await postAgency(bruno, "", "")).status).toBe(401);
  const other = await signUpAgency(bruno, "Bruno");
  expect((await postAgency(bruno, "Outra do Bruno", taken)).status).toBe(201);
  const individual = (await activeId(context))!;
  // The web of the stack keeps agencies off, so the API that has them on answers this browser. The request
  // goes through Playwright because the browser would mark it as coming from another origin.
  await context.route(`${webUrl}/api/**`, async (route) => {
    const response = await route.fetch({ url: route.request().url().replace(`${webUrl}/api`, agencyApiUrl) });
    await route.fulfill({ response });
  });
  const create = async (name: string, cnpj: string) => {
    await page.goto("/");
    await switcher(page).click();
    await expect(button(page, /^Criar /)).toHaveText(["Criar imobiliária"]);
    await button(page, "Criar imobiliária").click();
    await expect(page).toHaveURL("/criar-conta?tipo=imobiliaria");
    await page.getByLabel("Nome da conta").fill(name);
    await page.getByLabel("CNPJ", { exact: true }).fill(cnpj);
    await button(page, "Criar imobiliária").click();
  };
  const name = `Imobiliária da ${ana.name}`;

  await create(name, taken);
  await expect(page.getByText(/^Não foi possível usar este documento\./)).toBeVisible();
  await page.getByLabel("CNPJ", { exact: true }).fill(ownCnpj);
  await button(page, "Criar imobiliária").click();
  await expect(heading(page, "A conta está pronta")).toBeFocused();
  await expect(both(page)).toHaveText([`${name} Imobiliária · Titular`, `${ana.account} Conta individual · Titular`]);
  await button(page, "Ficar na conta atual").click();
  await expect(page).toHaveURL("/");
  expect(await activeId(context)).toBe(individual);

  const first = (await me(context)).workspaces!.find((account) => account.name === name)!;
  await create("Mesmo documento", ownCnpj);
  await expect(both(page).first()).toHaveText(`${name} Imobiliária · Titular`);
  await button(page, "Abrir a conta").click();
  await expect(switcher(page)).toHaveAccessibleName(`Conta ativa: ${name}, Imobiliária. Trocar de conta`);
  await create("Mesmo documento", ownCnpj);
  await expect(heading(page, "Esta conta já é sua")).toBeVisible();
  await expect(page.getByText(`Você já está em ${name}.`)).toBeVisible();

  const [one, two] = [newCnpj(), newCnpj()];
  expect((await postAgency(context, "Segunda", one)).status).toBe(201);
  // The same request twice at once.
  const twice = await Promise.all([postAgency(context, "Terceira", two), postAgency(context, "Terceira", two)]);
  expect(twice.map(({ status }) => status)).toEqual([201, 201]);
  expect(twice[1].body).toEqual(twice[0].body);

  const fourth = newCnpj();
  await create("Quarta", fourth);
  const refused = await Promise.all([fourth, taken, "123"].map((cnpj) => postAgency<Failure>(context, "Quarta", cnpj)));
  expect([refused[0].status, refused[0].body.error.code, refused[0].body.error.field]).toEqual([429, "daily_limit_reached", null]);
  for (const answer of refused) expect(answer).toEqual(refused[0]);
  await expect(page.getByRole("alert").filter({ hasText: refused[0].body.error.message })).toBeVisible();
  await expect(page.getByLabel("Nome da conta")).toHaveValue("Quarta");
  const again = await postAgency(context, "Segunda", ownCnpj);
  expect([again.status, again.body.data.id]).toEqual([201, first.id]);
  expect(await accountNames(context)).toEqual([ana.account, name, "Segunda", "Terceira"].toSorted());
  expect(await activeId(context)).toBe(first.id);
  expect(await accountNames(bruno)).toEqual([other.account, "Outra do Bruno"].toSorted());
});

test("who has an account joins an agency and stays where they were, and the agency never knows", async ({ context, newContext }) => {
  const ana = await signUpAgency(context, "Ana");
  const agency = (await activeId(context))!;
  const own = await newContext();
  const bruno = await signUpOwner(own, "Bruno");
  const individual = (await activeId(own))!;
  const [page, otherTab] = [await own.newPage(), await own.newPage()];
  await otherTab.goto("/clientes");
  await expect(otherTab.getByText(bruno.account).filter({ visible: true })).toBeVisible();
  await send(context, "POST", "/invitations", { email: bruno.email, role: "broker" });
  const message = await takeMail(bruno.email, invited);
  expect(message).toContain(ana.account);
  expect(message).not.toContain(bruno.account);

  const link = /http:\/\/\S+#token=\S+/.exec(message)![0];
  await page.goto(link);
  const box = page.getByRole("checkbox", { name: /^Li e aceito esta regra\./ });
  await expect(box).not.toBeChecked();
  await button(page, "Aceitar convite").click();
  await expect(page.getByText("Marque a caixa para aceitar o convite.")).toBeVisible();
  expect(await accountNames(own)).toEqual([bruno.account]);
  const lateTab = await own.newPage();
  await lateTab.goto("/convite");
  await lateTab.getByRole("checkbox", { name: /^Li e aceito esta regra\./ }).check();
  await box.check();
  await button(page, "Aceitar convite").click();
  await expect(heading(page, "Convite aceito")).toBeFocused();
  await expect(both(page)).toHaveText([`${ana.account} Imobiliária · Corretor`, `${bruno.account} Conta individual · Titular`]);
  expect(await activeId(own)).toBe(individual);
  await comeBack(otherTab);
  await expect(switcher(otherTab)).toHaveAccessibleName(`Conta ativa: ${bruno.account}, Conta individual. Trocar de conta`);
  await expect(stopped(otherTab)).toHaveCount(0);
  await button(page, "Ficar na conta atual").click();
  await expect(switcher(page)).toHaveAccessibleName(new RegExp(`^Conta ativa: ${bruno.account},`));
  // Pressed again, as after an answer that was lost.
  const again = lateTab.waitForResponse("**/api/opened-invitation/accept");
  await button(lateTab, "Aceitar convite").click();
  expect((await again).status()).toBe(409);
  await expect(lateTab.getByText("Você já participa desta conta. Ela aparece na sua lista de contas.")).toBeVisible();
  await lateTab.reload();
  await expect(heading(lateTab, "Você já aceitou este convite")).toBeVisible();
  await lateTab.goto("/");
  await lateTab.goto(link);
  await expect(heading(lateTab, "Você já aceitou este convite")).toBeVisible();
  await button(lateTab, "Ir para o Início").click();
  await expect(switcher(lateTab)).toHaveAccessibleName(new RegExp(`^Conta ativa: ${bruno.account},`));
  // Nobody else learns that it was accepted, not even who sent it.
  for (const stranger of [context, await newContext()]) {
    const theirs = await stranger.newPage();
    await theirs.goto(link);
    await expect(heading(theirs, "Este convite não vale mais")).toBeVisible();
  }
  expect(await activeId(own)).toBe(individual);
  expect(await accountNames(own)).toEqual([ana.account, bruno.account].toSorted());

  // Working in an agency says nothing more about its document than any other one in use does.
  const refused = await postAgency<Failure>(own, "Tentativa", ana.cnpj);
  expect([refused.status, refused.body.error]).toEqual([
    422,
    expect.objectContaining({ field: "document", message: "Não foi possível usar este documento. Fale com o suporte." }),
  ]);

  const joined = async () => (await auditRecords(context)).filter(({ entity, action }) => entity === "member" && action === "created");
  await expect.poll(async () => (await joined()).length).toBe(1);
  const seen = JSON.stringify([await get(context, "/members"), await get(context, "/invitations"), await auditRecords(context)]);
  expect(seen).toContain(bruno.name);
  for (const secret of [bruno.account, individual]) expect(seen).not.toContain(secret);
  expect(together(agency, individual)).toEqual([]);
});

test("with two invitations open, only the one on the screen is accepted", async ({ context, newContext }) => {
  const [first, second] = [context, await newContext()];
  const [ana, davi] = [await signUpAgency(first, "Ana"), await signUpAgency(second, "Davi")];
  const own = await newContext();
  const bruno = await signUpOwner(own, "Bruno");
  const individual = (await activeId(own))!;
  const boxOf = (page: Page) => page.getByRole("checkbox", { name: /^Li e aceito esta regra\./ });
  const links: string[] = [];
  for (const owner of [first, second]) {
    await send(owner, "POST", "/invitations", { email: bruno.email, role: "broker" });
    links.push(await emailLink(bruno.email, invited));
  }
  const show = async (link: string, account: string) => {
    const tab = await own.newPage();
    await tab.goto(link);
    await expect(heading(tab, `Convite para ${account}`)).toBeVisible();
    return tab;
  };
  const ofAna = [await show(links[0], ana.account), await show(links[0], ana.account), await show(links[0], ana.account)];
  const [accepting, leaving, late] = ofAna;
  await show(links[1], davi.account);
  for (const tab of ofAna) await boxOf(tab).check();
  const kept = async () => (await get<Schemas["OpenedInvitationDto"]>(own, "/opened-invitation")).workspace_name;

  for (const [tab, name, notice] of [
    [leaving, "Agora não", "Nada foi recusado."],
    [accepting, "Aceitar convite", "Nada foi aceito."],
  ] as const) {
    await expect(heading(tab, `Convite para ${ana.account}`)).toBeVisible();
    await button(tab, name).click();
    await expect(heading(tab, `Convite para ${davi.account}`)).toBeVisible();
    await expect(tab.getByRole("alert").filter({ hasText: notice })).toContainText(`agora mostra o da conta ${davi.account}.`);
    await expect(boxOf(tab)).not.toBeChecked();
    expect(await accountNames(own)).toEqual([bruno.account]);
    expect(await kept()).toBe(davi.account);
  }
  await button(accepting, "Aceitar convite").click();
  await expect(accepting.getByText("Marque a caixa para aceitar o convite.")).toBeVisible();
  expect(await accountNames(own)).toEqual([bruno.account]);
  await boxOf(accepting).check();
  await button(accepting, "Aceitar convite").click();
  await expect(heading(accepting, "Convite aceito")).toBeVisible();

  // The page left with the first one does not say that it was accepted.
  await button(late, "Aceitar convite").click();
  await expect(heading(late, "Nada foi aceito")).toBeVisible();
  expect(await accountNames(own)).toEqual([bruno.account, davi.account].toSorted());
  expect(await activeId(own)).toBe(individual);
  expect(await get<unknown[]>(first, "/members")).toHaveLength(1);
  const again = await show(links[0], ana.account);
  await boxOf(again).check();
  await button(again, "Aceitar convite").click();
  await expect(heading(again, "Convite aceito")).toBeVisible();
  expect(await accountNames(own)).toEqual([ana.account, bruno.account, davi.account].toSorted());
});

test("who loses the account in use chooses the next one, even when only one is left", async ({ context, newContext }) => {
  const ana = await signUpOwner(context, "Ana");
  const own = await newContext();
  const bia = await joinAccount(context, own, "Bia", "assistant");
  expect((await postIndividual(own, bia.cpf)).status).toBe(201);
  const page = await own.newPage();
  await page.goto("/clientes");
  await expect(switcher(page)).toHaveAccessibleName(new RegExp(`^Conta ativa: ${ana.account},`));
  const member = (await get<Schemas["MemberDto"][]>(context, "/members")).find(({ name }) => name === bia.name)!;
  await send(context, "DELETE", `/members/${member.id}`);

  for (const path of ["/contacts", "/deals", "/finance/books"]) {
    const { status, body } = await call<Failure>(own, "GET", path);
    expect([status, body.error.code], path).toEqual([403, "workspace_choice_required"]);
  }
  await page.reload();
  await expect(heading(page, /^Escolha (uma|outra) conta$/)).toBeVisible();
  await expect(inList(page, ana.account)).toHaveCount(0);
  await inList(page, "Conta Inventada").click();
  await expect(heading(page, /^Escolha/)).toHaveCount(0);
  await expect(page.getByRole("navigation").first()).toBeVisible();
  expect(await me(own)).toMatchObject({ workspace: { role: "owner" }, workspaces: [{ name: "Conta Inventada" }] });
});

type Account = {
  id: string;
  kind: Schemas["WorkspaceKindDto"];
  name: string;
  mark: string;
  guest: string;
  ids: Record<string, string>;
  book: string;
  personal: string;
  categories: { expense: string; sent: string; received: string };
};

const sendFile = async (context: BrowserContext, owner: { contact_id: string } | { deal_id: string }, name: string) =>
  context.request.post(`${webUrl}/api/contact-documents?${new URLSearchParams({ kind: "contract", ...owner })}`, {
    headers: { Origin: webUrl, "X-File-Name": name, "Content-Type": "application/octet-stream", ...(await shownAccount(context)) },
    data: Buffer.from("%PDF-1.7"),
  });

async function authorize(context: BrowserContext, property: string, signer: string, given_to: string) {
  const terms = { purpose: "sale", signer_ids: [signer], given_to, is_exclusive: false, starts_on: today, has_no_end: true };
  const response = await context.request.post(`${webUrl}/api/properties/${property}/authorizations?action_id=${randomUUID()}`, {
    headers: { Origin: webUrl, ...(await shownAccount(context)) },
    multipart: { terms: JSON.stringify(terms), file: { name: "autorizacao.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.7") } },
  });
  expect(response.status(), await response.text()).toBe(201);
  return ((await response.json()) as Schemas["PropertyAuthorizationResponse"]).data.id;
}

const authorizationWrites = (path: string): [string, string, object?][] => [
  ["POST", `${path}/ending`, { version: 1, last_day: today }],
  ["POST", `${path}/file/reveals`],
];
const sendBytes = async (context: BrowserContext, path: string) =>
  context.request.post(`${webUrl}/api${path}`, {
    headers: { Origin: webUrl, "X-File-Name": "cruzado.pdf", "Content-Type": "application/octet-stream", ...(await shownAccount(context)) },
    data: Buffer.from("%PDF-1.7"),
  });
const sendAuthorizationFile = (context: BrowserContext, path: string) => sendBytes(context, `${path}/file?version=1&replaces_file=true`);

const sendRentalFile = (context: BrowserContext, rental: string) => sendBytes(context, `${rental}/files?kind=contract`);

/** A rental of the property, already adjusted once so that there is something to undo, with its contract and a receipt in this month. */
async function rent(context: BrowserContext, id: string, landlord: string, mark: string) {
  const tenant = await send<{ id: string }>(context, "POST", "/contacts", { name: `Inquilino ${mark}`, whatsapp: newPhone() });
  const { version: property_version } = await get<Schemas["PropertyDto"]>(context, `/properties/${id}`);
  const terms = {
    kind: "residential", starts_on: "2026-01-02", has_no_end: true, landlord_ids: [landlord], tenant_ids: [tenant.id],
    rent_cents: 250_000, due_day: 10, adjustment_index: `Índice ${mark}`,
    // Without it there is no control of the months.
    management: { rent_receiver: "broker", fee_percentage: "10", fee_base: "rent", transfer_day: 15 },
  } satisfies Schemas["PropertyRentalTerms"];
  const rentals = `/properties/${id}/rentals`;
  const { id: rental, version } = await send<Schemas["PropertyRentalDto"]>(context, "POST", `${rentals}?action_id=${randomUUID()}`, {
    property_version, terms,
  });
  const adjusted = await send<Schemas["PropertyRentalDto"]>(context, "POST", `${rentals}/${rental}/adjustments`, {
    version, agreed_rent_cents: 260_000, starts_on: today, from_rent_cents: terms.rent_cents,
  });
  const response = await sendRentalFile(context, `${rentals}/${rental}`);
  expect(response.status(), await response.text()).toBe(201);
  const file = ((await response.json()) as Schemas["PropertyRentalFileResponse"]).data.id;
  const one = `${rentals}/${rental}`;
  const { rental_version } = await get<Schemas["PropertyRentalMonthControlDto"]>(context, `${one}/month-control`);
  await send(context, "PUT", `${one}/month-control`, { rental_version, first_month: thisMonth, charged_month: "current" });
  const month = `${one}/months/${thisMonth}`;
  const about = await get<Schemas["PropertyRentalMonthDetailDto"]>(context, month);
  await send(context, "POST", `${month}/records`, {
    action_id: randomUUID(), rental_version: about.rental_version, month_version: 0, record: { kind: "receipt", on: today, amount_cents: 1_000 },
  });
  const [record] = await get<Schemas["PropertyRentalMonthChangeDto"][]>(context, `${month}/changes`);
  return { rentals: rental, "rental-adjustments": adjusted.last_adjustment!.id, "rental-files": file, "rental-month-records": record.id };
}

/** Every write of a rental but sending a file, with the records of the given account in the body. */
function rentalWrites(path: string, { contacts, "rental-adjustments": adjustment, "rental-files": file, "rental-month-records": record }: Account["ids"]) {
  const terms = { kind: "residential", starts_on: "2026-01-02", has_no_end: true, landlord_ids: [contacts], tenant_ids: [contacts], rent_cents: 1_000, due_day: 1 };
  const month = `${path}/months/${thisMonth}`;
  const versions = { rental_version: 2, month_version: 1 };
  const amounts = { ...versions, rent_cents: 1_000, fee_cents: 100 };
  const inQuery = "rental_version=2&month_version=1";
  const writes: [string, string, object?][] = [
    ["PUT", `${path}/month-control`, { rental_version: 2, first_month: thisMonth, charged_month: "current" }],
    ["PUT", `${month}/amounts`, { ...amounts, action_id: randomUUID() }],
    ["POST", `${month}/contract-amounts`, { ...amounts, action_id: randomUUID() }],
    ["POST", `${month}/dismissal`, versions],
    ["DELETE", `${month}/dismissal?${inQuery}`],
    ["POST", `${month}/records`, { ...versions, action_id: randomUUID(), record: { kind: "receipt", on: today, amount_cents: 1_000 } }],
    ["DELETE", `${month}/records/${record}?${inQuery}`],
    ["PUT", path, { version: 2, terms }],
    ["POST", `${path}/adjustments`, { version: 2, agreed_rent_cents: 300_000, starts_on: today, from_rent_cents: 260_000 }],
    ["DELETE", `${path}/adjustments/${adjustment}?version=2`],
    ["PUT", `${path}/end`, { version: 2, ends_on: "2099-01-01" }],
    ["POST", `${path}/renewal-dismissal?version=2`],
    ["POST", `${path}/penalty-previews`, { ended_on: today, agreed_penalty_cents: 1_000 }],
    ["POST", `${path}/ending`, { version: 2, ended_on: today }],
    ["DELETE", `${path}/ending?version=2`],
    ["POST", `${path}/files/${file}/reveals`],
    ["DELETE", `${path}/files/${file}`],
    ["DELETE", `${path}?version=2`],
  ];
  return writes;
}

const floorPlan = { name: "2 quartos", category: "apartment", availability: "available" } satisfies Schemas["AddFloorPlanBody"]["floor_plan"];

/** A development with a floor plan, a unit, a price list already corrected, and a ready image in each album. */
async function launch(context: BrowserContext, mark: string) {
  const { id, developer } = await send<Schemas["DevelopmentDto"]>(context, "POST", "/developments", {
    action_id: randomUUID(), name: `Residencial ${mark}`, developer_name: `Construtora ${mark}`,
    category: "apartment", state: "GO", city: "Goiânia", district: `Setor ${mark}`,
  });
  const one = `/developments/${id}`;
  const plan = await send<Schemas["FloorPlanDto"]>(context, "POST", `${one}/floor-plans`, {
    action_id: randomUUID(), floor_plan: { ...floorPlan, name: `Planta ${mark}` },
  });
  const listOf = async (price_cents: number) => ({
    catalog_version: (await get<Schemas["DevelopmentDto"]>(context, one)).catalog_version,
    starts_on: today,
    prices: [{ floor_plan_id: plan.id, price_cents }],
  });
  const list = await send<Schemas["PriceListDetailDto"]>(context, "POST", `${one}/price-lists`, { action_id: randomUUID(), ...(await listOf(50_000_000)) });
  await send(context, "PUT", `${one}/price-lists/${list.id}`, await listOf(51_000_000));
  const unit = await send<Schemas["UnitDto"]>(context, "POST", `${one}/units`, {
    action_id: randomUUID(), unit: { floor_plan_id: plan.id, number: `Unidade ${mark}` },
  });

  const photos: string[] = [];
  const files = await photosOf(context, "tomato", "teal");
  for (const [index, album] of [`${one}/photos`, `${one}/floor-plans/${plan.id}/photos`].entries()) {
    const query = `action_id=${randomUUID()}&batch_id=${randomUUID()}&place=1`;
    photos.push((await send<{ id: string }>(context, "POST", `${album}?${query}`, files[index].buffer)).id);
    // Ready first: the preparation changes the readings by itself.
    const status = async () => (await get<Schemas["PropertyPhotoDto"][]>(context, album))[0].status;
    await expect.poll(status, { timeout: 60_000 }).toBe("ready");
  }
  return {
    developments: id, developers: developer.id, "floor-plans": plan.id, "price-lists": list.id,
    "development-photos": photos[0], "floor-plan-photos": photos[1], units: unit.id,
  };
}

/** Every write of what is inside a development, with the records of the given account in the address. */
function launchWrites(path: string, ids: Account["ids"]) {
  const plan = `${path}/floor-plans/${ids["floor-plans"]}`;
  const list = `${path}/price-lists/${ids["price-lists"]}`;
  const prices = [{ floor_plan_id: ids["floor-plans"], price_cents: 1_000 }];
  const unit = `${path}/units/${ids.units}`;
  const ends_at = new Date(Date.now() + 86_400_000).toISOString();
  const writes: [string, string, object?][] = [
    ["PUT", plan, { version: 1, floor_plan: { ...floorPlan, name: "Trocada" } }],
    ["PUT", `${plan}/availability`, { version: 1, availability: "unavailable" }],
    ["PUT", list, { catalog_version: 1, starts_on: today, prices }],
    ["DELETE", `${list}?catalog_version=1`],
    ...[`${path}/photos/${ids["development-photos"]}`, `${plan}/photos/${ids["floor-plan-photos"]}`].flatMap((photo): [string, string, object?][] => [
      ["PATCH", photo, { caption: "Trocada" }],
      ["POST", `${photo}/preparation`],
      ["DELETE", photo],
    ]),
    ["PUT", unit, { version: 1, unit: { floor_plan_id: ids["floor-plans"], number: "Trocada" } }],
    ["PUT", `${unit}/check`, { version: 1 }],
    ["POST", `${unit}/reservation`, { version: 1, action_id: randomUUID(), deal_id: ids.deals, ends_at, accepts_missing_registration: true }],
    ["PUT", `${unit}/reservation`, { version: 1, ends_at }],
    ["DELETE", `${unit}/reservation?version=1`],
    ["PUT", `${unit}/sale`, { version: 1 }],
    ["DELETE", `${unit}/sale?version=1`],
    ["DELETE", `${unit}?version=1`],
    ["POST", `${unit}/restoration`, { version: 1 }],
    ["DELETE", `${plan}?version=1`],
  ];
  return writes;
}

const panel = (name: string, book: string): Schemas["RegisterDashboardBody"] => ({
  name,
  cards: [
    {
      id: "expense", kind: "numbers", title: name, width: 3, height: 3, chart: "number",
      source: "finance_results", measures: ["expense"], period: "this_month", filter: { book_id: book },
    },
  ],
});

/** The numbers of the active account are only its own, and what is of the other one is as if it did not exist. */
async function readNumbers(context: BrowserContext, active: Account, other: Account) {
  const count = (id: string, source: "customers" | "open_deals", filter?: Schemas["DashboardFilterDto"]): Schemas["DashboardAskDto"] => ({
    id, source, measures: ["count"], filter,
  });
  const expense = (id: string, filter: Schemas["DashboardFilterDto"]): Schemas["DashboardAskDto"] => ({
    id, source: "finance_results", measures: ["expense"], period: "this_month", filter,
  });
  const available = (id: string, book_id: string, card_id: string): Schemas["DashboardAskDto"] => ({
    id, source: "credit_card", measures: ["available"], filter: { book_id, card_id },
  });
  const cards = [
    count("customers", "customers"),
    count("deals", "open_deals"),
    count("stage", "open_deals", { stage_id: active.ids.stages }),
    expense("book", { book_id: active.book }),
    expense("category", { book_id: active.book, category_id: active.categories.expense }),
    available("card", active.book, active.ids.cards),
    count("their-stage", "open_deals", { stage_id: other.ids.stages }),
    expense("their-book", { book_id: other.book }),
    expense("their-category", { book_id: active.book, category_id: other.categories.expense }),
    available("their-card", active.book, other.ids.cards),
    available("their-card-and-book", other.book, other.ids.cards),
  ];
  const numbers = await send<Schemas["DashboardNumbersDto"][]>(context, "POST", "/dashboard-numbers", { cards });
  const lists = await Promise.all(["/contacts", "/deals"].map((path) => get<unknown[]>(context, `${path}?per_page=100`)));
  expect(numbers.map(({ id, state, columns }) => [id, state, columns[0]?.total])).toEqual([
    ["customers", "ok", lists[0].length],
    ["deals", "ok", lists[1].length],
    ["stage", "ok", 0],
    ["book", "ok", 100],
    ["category", "ok", 100],
    ["card", "ok", 500_000],
    ...["their-stage", "their-book", "their-category", "their-card", "their-card-and-book"].map((id) => [id, "no_access", undefined]),
  ]);
  expect(numbers.flatMap(({ credit_card }) => credit_card?.name ?? [])).toEqual([`Cartão ${active.mark}`]);
  for (const text of [other.mark, other.name]) expect(JSON.stringify(numbers)).not.toContain(text);
  return { cards };
}

/** One record of each kind in the active account, with its mark in every text. */
async function fillAccount(context: BrowserContext, mark: string): Promise<Account> {
  const { workspace, workspaces } = await me(context);
  const { id, name, kind } = workspaces!.find((account) => account.id === workspace!.id)!;
  const [member] = await get<Schemas["MemberDto"][]>(context, "/members");
  const create = async (path: string, body: object) => (await send<{ id: string }>(context, "POST", path, body)).id;
  const contact = await create("/contacts", {
    name: `Cliente ${mark}`,
    whatsapp: newPhone(),
    birth_date: `1984${today.slice(4)}`,
    ...(kind === "agency" && { ownership: "me" }),
  });
  const deal = await create("/deals", { contact_id: contact, intent: "buy", property_title: `Casa ${mark}`, value_cents: 30_000_000 });
  const guest = `${mark.toLowerCase()}.${newPerson("X").email}`;
  const ids: Record<string, string> = {
    contacts: contact,
    deals: deal,
    "follow-ups": await create("/follow-ups", { action: `Ligar ${mark}`, due_on: today, assignee_id: member.id, contact_id: contact }),
    activities: await create("/activities", { contact_id: contact, kind: "note", occurred_at: "2026-01-02T12:00:00Z", text: `Nota ${mark}` }),
    labels: await create("/labels", { name: `Etiqueta ${mark}`, color: "blue" }),
    stages: await create("/stages", { name: `Etapa ${mark}` }),
    "lead-forms": await create("/lead-forms", {
      name: `Formulário ${mark}`,
      intent: "buy",
      sites: ["https://site.example"],
      consent_text: `Autorizo a ${mark} a falar comigo sobre imóveis.`,
    }),
    "contract-templates": await create("/contract-templates", {
      action_id: randomUUID(), kind: "contract", name: `Modelo ${mark}`, text: `Contrato da ${mark}`,
    }),
    invitations: await create("/invitations", { email: guest, role: "broker" }),
    members: member.id,
    // An agency cannot register one yet, so only its lists are read: `agency-properties.spec.ts` reads the rest.
    ...(kind === "individual" && {
      properties: await create("/properties", {
        action_id: randomUUID(), purpose: "sale_and_rent", category: "apartment", state: "GO", city: "Goiânia", district: `Setor ${mark}`,
      }),
    }),
  };
  if (ids.properties) {
    await send(context, "PUT", `/properties/${ids.properties}/owners`, { version: 1, contact_ids: [contact] });
    ids.authorizations = await authorize(context, ids.properties, contact, `Corretora ${mark}`);
    Object.assign(ids, await rent(context, ids.properties, contact, mark), await launch(context, mark));
  }
  await send(context, "POST", `/deals/${deal}/checklist`, { text: `Item ${mark}` });
  const book = await createBook(context, `Livro ${mark}`, "business");
  const personal = await createBook(context, `Pessoal ${mark}`, "personal");
  expect((await sendFile(context, { contact_id: contact }, `contrato-${mark}.pdf`)).status()).toBe(201);
  const entry = await createEntry(context, book, { category: "Marketing", date: today, amount: 100, description: `Gasto ${mark}` });
  ids.accounts = await create(`/finance/books/${book.id}/accounts`, { name: `Conta ${mark}` });
  await send(context, "PUT", `/finance/books/${book.id}/accounts/${ids.accounts}/balances/2026-01-02`, { amount: 100, version: null });
  ids.cards = await create(`/finance/books/${book.id}/cards`, { name: `Cartão ${mark}`, limit: 500_000, closing_day: 10, due_day: 20 });
  const charge = await create(`/finance/books/${book.id}/charges`, {
    action_id: randomUUID(), name: `Cobrança ${mark}`, payment_method: "pix", amount: 100, frequency: "monthly", due_day: 10, notice_day: 5,
    category: book.category("Marketing"), responsible: member.id, notify: true, paid_until: "2026-09-10",
  });
  await expect.poll(async () => (await auditRecords(context)).map(({ entity_id }) => entity_id), { timeout: 30_000 }).toContain(charge);
  const [record] = await auditRecords(context);
  ids.dashboards = await create("/dashboards", panel(`Painel ${mark}`, book.id));
  return {
    id,
    kind,
    name,
    mark,
    guest,
    book: book.id,
    personal: personal.id,
    categories: {
      expense: book.category("Marketing"),
      sent: book.category("Retiradas dos sócios"),
      received: personal.category("Outras receitas"),
    },
    ids: { ...ids, entries: entry.id, charges: charge, "audit-records": record.id },
  };
}

const ofThePerson = /^\/api\/(departures|health|me|marketing-consent|opened-invitation|profile|sessions|sign-ups|terms|two-factor)(\/|$)/;

/** In the contract and not served yet. Whoever serves them takes this out: `/api/site` is of the account, and `/api/public` of nobody. */
const ofTheSite = /^\/api\/(site|public\/(sites|site-photos|site-portraits))(\/|$)/;

/** Of our team and of no account. It is off here: `creci-check.spec.ts` turns it on and asks for all of it from outside the team. */
const ofOurTeam = /^\/api\/platform\//;

/** Off here: `catalogue.spec.ts` turns it on, with accounts that must not see each other's. */
const ofTheCatalogue = /^\/api\/catalogue\//;

/** Every reading of an account in the contract, with the records of the given one in the address. */
function readings({ ids, book, personal }: Account) {
  const [year, month] = today.split("-").map(Number);
  const query = `year=${year}&month=${month}&view=to_review&per_page=100&company_book=${book}&personal_book=${personal}`;
  const missing: string[] = [];
  const found = Object.entries(openapi.paths).flatMap(([template, methods]) => {
    if (!("get" in methods) || [ofThePerson, ofTheSite, ofOurTeam, ofTheCatalogue].some((others) => others.test(template))) return [];
    // The entry of the account was not paid with a card, so it has no invoice.
    const known = !template.endsWith("/invoice") && Object.entries(ids).find(([kind]) => template.includes(`/${kind}/{id}`));
    const path = template.replace("/api", "").replace("{book_id}", book).replace("{contact_id}", ids.contacts)
      .replace("{authorization_id}", ids.authorizations ?? "{authorization_id}")
      .replace("{rental_id}", ids.rentals ?? "{rental_id}").replace("{floor_plan_id}", ids["floor-plans"] ?? "{floor_plan_id}")
      .replace("{price_list_id}", ids["price-lists"] ?? "{price_list_id}").replace("{unit_id}", ids.units ?? "{unit_id}")
      .replace("{month}", thisMonth).replace("{id}", known ? known[1] : "{id}");
    if (path.includes("{")) {
      missing.push(template);
      return [];
    }
    const kind = template.endsWith("/rental-month-notices") ? "&kind=late" : "&kind=business";
    const owner = template.endsWith("/contact-documents") ? `&contact_id=${ids.contacts}` : "";
    const balance = template.endsWith("/balance-check") ? `&date=${today}&amount=200` : "";
    const group = template === "/api/departure-preview/customers" ? "&group=goes" : "";
    return [{ template, path: `${path}?${query}${kind}${owner}${balance}${group}`, byAddress: template.includes("{") }];
  });
  return { found, missing };
}

const ofAnAgency = [
  "/api/agency-rule",
  "/api/broker-requests",
  "/api/contacts/ownership-reviews",
  "/api/contacts/{id}/erasure-items",
  "/api/erasure-requests",
  "/api/member-departures",
  "/api/member-departures/erasures-to-confirm",
  "/api/owner-notices",
  "/api/ownership-requests",
];
/** Refused to the owner, who leaves no account. */
const ofADeparture = ["/api/departure-preview", "/api/departure-preview/customers"];
/** Without the key, the chat does not exist: `assistant-conversations.spec.ts` keeps its accounts apart. */
const ofTheChat = ["/api/assistant", "/api/assistant/conversations"];

/** Still closed to the agencies, which already read their properties. */
const closedToAgencies = /^\/api\/(developers|developments|finance\/rental-fees|properties\/rental-month)/;
/** What the team of an agency reads of a property. An individual account has no team. */
const ofTheTeam = "/api/properties/{id}/overview";
/** The file of customers and deals is only of the owner of an individual account. */
const ofAnIndividual = "/api/account-export";
/** What came with a broker who left an agency. None arrives in an agency: `agency-properties.spec.ts` reads one there. */
const ofAnArrival = "/api/properties/{id}/arrival";

function statusOf(template: string, { kind }: Account) {
  if (ofTheChat.includes(template)) return 404;
  // The customers of this scene were not removed.
  if (template === "/api/contacts/{id}/restoration") return 404;
  // Only a property of an agency has a captor who follows its deals.
  if (kind === "individual" && template === "/api/properties/{id}/followed-deals") return 404;
  if (kind === "agency" ? closedToAgencies.test(template) || template === ofAnArrival : template === ofTheTeam) return 404;
  if (kind === "agency" && template === ofAnIndividual) return 403;
  return ofADeparture.includes(template) || (kind === "individual" && ofAnAgency.includes(template)) ? 403 : 200;
}

/** The address of an image is signed again at each reading. */
const unsigned = (answer: unknown) => JSON.stringify(answer).replace(/\?[^"]*X-Amz-[^"]*/g, "");

async function readAll(context: BrowserContext, account: Account) {
  const { found } = readings(account);
  const answers = await Promise.all(found.map(({ path }) => call(context, "GET", path)));
  expect(found.map(({ template }, index) => [template, answers[index].status])).toEqual(
    found.map(({ template }) => [template, statusOf(template, account)]),
  );
  return Object.fromEntries(found.map(({ template }, index) => [template, unsigned(answers[index])]));
}

/** Readings of the active account that name records of the other one in the query. */
const queriesWith = ({ ids, book, personal, categories }: Account, active: Account): [string, number][] => [
  [`/contact-documents?contact_id=${ids.contacts}`, 200],
  [`/contact-documents?deal_id=${ids.deals}`, 200],
  [`/contacts?label_id=${ids.labels}`, 200],
  [`/deals?label_id=${ids.labels}`, 200],
  [`/deals?contact_id=${ids.contacts}`, 200],
  [`/deals?stage_id=${ids.stages}`, 200],
  [`/deals/board?label_id=${ids.labels}`, 200],
  [`/follow-ups?contact_id=${ids.contacts}`, 200],
  [`/follow-ups?deal_id=${ids.deals}`, 200],
  [`/audit-records?entity_id=${ids.contacts}`, 200],
  [`/finance/books?member_id=${ids.members}`, 200],
  [`/finance/books/${active.book}/entries?category=${categories.expense}`, 200],
  [`/finance/reconciliation?year=2026&company_book=${book}&personal_book=${personal}`, 404],
  [`/finance/reconciliation?year=2026&company_book=${active.book}&personal_book=${personal}`, 404],
  [`/finance/reconciliation?year=2026&company_book=${book}&personal_book=${active.personal}`, 404],
];

const transfer = (sender: Account, receiver: Account) => ({
  action_id: randomUUID(),
  date: today,
  amount: 100,
  status: "settled",
  description: "Cruzado",
  sender: { book: sender.book, category: sender.categories.sent },
  receiver: { book: receiver.personal, category: receiver.categories.received },
});

/** Writes in the active account whose body names records of the other one of the same person, and the field refused. */
function writesWith(other: Account, active: Account): [string, string, object, number, string | null][] {
  const deal = { intent: "buy", property_title: "Cruzado", value_cents: 1_000 };
  const followUp = { action: "Cruzado", due_on: today };
  const activity = { kind: "note", occurred_at: "2026-01-02T12:00:00Z", text: "Cruzado" };
  const own = active.ids;
  const theirs = other.ids;
  const entry = { action_id: randomUUID(), date: today, amount: 100, description: "Cruzado", payment_method: "pix", status: "settled", frequency: "once" };
  const charge = {
    action_id: randomUUID(), name: "Cruzado", payment_method: "pix", amount: 100, frequency: "monthly", due_day: 10, notice_day: 5,
    category: active.categories.expense, responsible: own.members, notify: true, paid_until: "2026-09-10",
  };
  const books = `/finance/books/${active.book}`;
  return [
    ["POST", "/deals", { ...deal, contact_id: theirs.contacts }, 422, "contact_id"],
    ["PATCH", `/deals/${own.deals}`, { version: 1, assignee_ids: [theirs.members] }, 422, "assignee_ids"],
    ["POST", `/deals/${own.deals}/place`, { version: 1, stage_id: theirs.stages, place: "last" }, 422, "stage_id"],
    ["PATCH", `/deals/${own.deals}/labels`, { add: [theirs.labels], remove: [] }, 422, "add"],
    ["PATCH", `/contacts/${own.contacts}/labels`, { add: [theirs.labels], remove: [] }, 422, "add"],
    ["PUT", `/contacts/${own.contacts}/assignee`, { version: 1, assignee_id: theirs.members }, ...(active.kind === "agency" ? ([422, "assignee_id"] as const) : ([403, null] as const))],
    ["POST", `/contacts/${own.contacts}/merge`, { version: 1, other_id: theirs.contacts, other_version: 1 }, 404, null],
    ["POST", "/follow-ups", { ...followUp, assignee_id: own.members, contact_id: theirs.contacts }, 422, "contact_id"],
    ["POST", "/follow-ups", { ...followUp, assignee_id: own.members, contact_id: own.contacts, deal_id: theirs.deals }, 422, "deal_id"],
    ["POST", "/follow-ups", { ...followUp, assignee_id: theirs.members, contact_id: own.contacts }, 422, "assignee_id"],
    ["POST", "/activities", { ...activity, contact_id: theirs.contacts }, 422, "contact_id"],
    ["POST", "/activities", { ...activity, deal_id: theirs.deals }, 422, "deal_id"],
    ["POST", "/finance/transfers", transfer(active, other), 404, null],
    ["POST", "/finance/transfers", transfer(other, active), 404, null],
    ["POST", "/finance/transfers", transfer(other, other), 404, null],
    ["POST", `${books}/entries`, { ...entry, category: other.categories.expense }, 422, "category"],
    ["POST", `${books}/charges`, { ...charge, responsible: theirs.members }, 422, "responsible"],
    ["POST", `${books}/charges`, { ...charge, category: other.categories.expense }, 422, "category"],
  ];
}

test("the site of a broker, the area of our team and the catalogue are in the contract and answer as a route that does not exist", async ({ context }) => {
  await signUpOwner(context, "Ana");
  const unknown = await call(context, "GET", "/nope");
  expect(unknown.status).toBe(404);
  const { id } = await me(context);
  const readingsOf = (kind: RegExp) =>
    Object.entries(openapi.paths).flatMap(([template, methods]) => ("get" in methods && kind.test(template) ? [template] : []));
  const [site, team, catalogue] = [ofTheSite, ofOurTeam, ofTheCatalogue].map(readingsOf);
  expect([site.length, team.length, catalogue.length]).toEqual([18, 5, 10]);
  for (const template of [...site, ...team, ...catalogue]) {
    const path = template.replace("/api", "").replace("{user_id}", id).replace("{width}", "320").replace("{code}", "IM-0042").replace("{address}", "ana-exemplo")
      .replace(/\{[^}]*\}/g, randomUUID());
    // The server of the pages asks this one, and it says so of any address without a site.
    const nowhere = { status: 200, body: { data: { outcome: "not_found", path: null, is_indexed: false } } };
    expect(await call(context, "GET", path), template).toEqual(template.endsWith("/resolution") ? nowhere : unknown);
  }
});

test("nothing of one account shows or changes in another of the same person", async ({ page, context }) => {
  test.setTimeout(240_000);
  const ana = await signUpOwner(context, "Ana");
  const own = await fillAccount(context, "Aurora");
  const { body } = await postAgency(context, `Imobiliária ${ana.name}`, newCnpj());
  await open(context, body.data.id);
  const agency = await fillAccount(context, "Boreal");
  expect(readings(own).missing).toEqual([
    "/api/assistant/conversations/{id}",
    "/api/departure-preview/customers/{id}",
    "/api/finance/books/{book_id}/cards/{id}/invoices/{closing_on}",
    "/api/finance/books/{book_id}/confirmed-imports/{id}",
    "/api/finance/books/{book_id}/entries/{id}/invoice",
    "/api/finance/books/{book_id}/loans/{id}/payments",
    "/api/finance/books/{book_id}/statement-imports/{id}",
    "/api/finance/transfers/{id}",
    "/api/member-departures/{id}",
  ]);
  const before: Record<string, unknown> = {};

  for (const [active, other] of [[own, agency], [agency, own]]) {
    await open(context, active.id);
    const answers = await readAll(context, active);
    before[active.id] = answers;
    const seen = JSON.stringify(answers);
    const strangers = [other.mark, other.mark.toLowerCase(), other.name, other.id, other.book, other.personal, ...Object.values(other.ids)];
    for (const text of strangers) expect(seen.includes(text), `${text} in ${active.mark}`).toBe(false);
    // What was looked for is there when the account is the right one.
    for (const text of [active.mark, active.mark.toLowerCase(), active.book, active.personal, ...Object.values(active.ids)]) {
      expect(seen.includes(text), `${text} of ${active.mark}`).toBe(true);
    }

    const byAddress = readings(other).found.filter((reading) => reading.byAddress);
    expect(byAddress.length).toBeGreaterThan(15);
    for (const { path, template } of byAddress) {
      // What is only of an agency is refused before looking for the record: the answer is the same as for their own.
      const expected = statusOf(template, active) === 403 ? 403 : 404;
      expect((await call(context, "GET", path)).status, `GET ${path}`).toBe(expected);
    }
    const writes: [string, string, object?][] = [
      ["PATCH", `/contacts/${other.ids.contacts}`, { version: 1, name: "Trocado" }],
      ["DELETE", `/contacts/${other.ids.contacts}`],
      ["PATCH", `/deals/${other.ids.deals}`, { version: 1, property_title: "Trocado" }],
      ["DELETE", `/deals/${other.ids.deals}`],
      ["DELETE", `/follow-ups/${other.ids["follow-ups"]}`],
      ["DELETE", `/activities/${other.ids.activities}`],
      ["PATCH", `/labels/${other.ids.labels}`, { name: "Trocada" }],
      ["PATCH", `/stages/${other.ids.stages}`, { name: "Trocada" }],
      ["PATCH", `/lead-forms/${other.ids["lead-forms"]}`, { version: 1, name: "Trocado" }],
      ["PUT", `/contract-templates/${other.ids["contract-templates"]}`, { version: 1, kind: "contract", name: "Trocado", text: "Trocado" }],
      ["DELETE", `/contract-templates/${other.ids["contract-templates"]}`],
      ["DELETE", `/invitations/${other.ids.invitations}`],
      ["PATCH", `/members/${other.ids.members}`, { role: "assistant" }],
      ["DELETE", `/finance/books/${other.book}/entries/${other.ids.entries}?version=1`],
      ["PUT", `/dashboards/${other.ids.dashboards}`, { version: 1, ...panel("Trocado", active.book) }],
      ["DELETE", `/dashboards/${other.ids.dashboards}`],
    ];
    if (other.ids.properties) {
      const property = `/properties/${other.ids.properties}`;
      writes.push(
        ["PATCH", property, { version: 1, district: "Trocado" }],
        ["PUT", `${property}/status`, { version: 1, status: "reserved" }],
        ["DELETE", `${property}?version=1`],
        ["POST", `${property}/restoration`],
        ["POST", `${property}/arrival/reviewed`],
        ...authorizationWrites(`${property}/authorizations/${other.ids.authorizations}`),
        ...rentalWrites(`${property}/rentals/${other.ids.rentals}`, other.ids),
      );
      expect((await sendRentalFile(context, `${property}/rentals/${other.ids.rentals}`)).status()).toBe(404);
      expect((await sendAuthorizationFile(context, `${property}/authorizations/${other.ids.authorizations}`)).status()).toBe(404);
    }
    const asked = await readNumbers(context, active, other);
    const answered = [];
    for (const [method, path, data] of writes) answered.push([method, path, (await call(context, method, path, data)).status]);
    expect(answered).toEqual(writes.map(([method, path]) => [method, path, 404]));

    const queried = [];
    for (const [path] of queriesWith(other, active)) {
      const { status, body } = await call(context, "GET", path);
      const shown = JSON.stringify(body);
      for (const text of strangers) expect(shown.includes(text), `${text} in ${path}`).toBe(false);
      queried.push([path, status]);
    }
    expect(queried).toEqual(queriesWith(other, active));
    const crossed = writesWith(other, active);
    const refused = [];
    for (const [method, path, data] of crossed) {
      const { status, body } = await call<Failure>(context, method, path, data);
      refused.push([method, path, data, status, body.error.field]);
      for (const text of [other.mark, other.name]) expect(JSON.stringify(body)).not.toContain(text);
    }
    expect(refused).toEqual(crossed);
    expect((await sendFile(context, { contact_id: other.ids.contacts }, "cruzado.pdf")).status()).toBe(404);
    expect((await sendFile(context, { deal_id: other.ids.deals }, "cruzado.pdf")).status()).toBe(404);

    // A page of the other account, which missed the switch.
    const late = { Origin: webUrl, "X-Workspace-Id": other.id };
    for (const { path } of readings(other).found) {
      const response = await context.request.get(`${webUrl}/api${path}`, { headers: late });
      expect([response.status(), ((await response.json()) as Failure).error.code], path).toEqual([409, "workspace_changed"]);
    }
    const saved = await context.request.post(`${webUrl}/api/contacts`, { headers: late, data: { name: "Perdido", whatsapp: newPhone() } });
    expect([saved.status(), ((await saved.json()) as Failure).error.code]).toEqual([409, "workspace_changed"]);
    const numbers = await context.request.post(`${webUrl}/api/dashboard-numbers`, { headers: late, data: asked });
    expect([numbers.status(), ((await numbers.json()) as Failure).error.code]).toEqual([409, "workspace_changed"]);
  }
  for (const account of [own, agency]) {
    await open(context, account.id);
    expect(await readAll(context, account), account.mark).toEqual(before[account.id]);
    // The transfer refused above only for its books is a good one.
    await send(context, "POST", "/finance/transfers", transfer(account, account));
  }

  for (const [account, other] of [[own, agency], [agency, own]]) {
    const message = await takeMail(account.guest, invited);
    expect(message).toContain(account.name);
    for (const text of [other.name, other.mark]) expect(message).not.toContain(text);
  }

  await page.goto("/");
  for (const [active, other] of [[own, agency], [agency, own]]) {
    await switcher(page).click();
    await inList(page, active.name).click();
    await expect(switcher(page)).toHaveAccessibleName(new RegExp(`^Conta ativa: ${active.name},`));
    await expect(page).toHaveURL("/");
    const pages: [string, string][] = [
      ["/clientes", `Cliente ${active.mark}`],
      ["/negocios", `Etapa ${active.mark}`],
      ["/agenda?ver=follow-ups", `Ligar ${active.mark}`],
      [`/financeiro/lancamentos`, `Gasto ${active.mark}`],
      ["/configuracoes/formularios", `Formulário ${active.mark}`],
      ["/configuracoes/membros", active.guest],
    ];
    for (const [path, text] of pages) {
      await page.goto(path);
      await expect(page.getByText(text).filter({ visible: true }).first(), path).toBeVisible();
      await expect(page.getByText(new RegExp(other.mark, "i")), path).toHaveCount(0);
    }
    await page.goto("/configuracoes/auditoria");
    await expect(button(page, /^Ver alterações/).first()).toBeVisible();
    await expect(page.getByText(new RegExp(other.mark, "i"))).toHaveCount(0);
    // The address of a record or of a book of the other account opens nothing of it.
    for (const [path, title] of [
      [`/clientes/${other.ids.contacts}`, "Não encontramos este cliente"],
      [`/negocios/${other.ids.deals}`, "Não encontramos este negócio"],
      [`/financeiro/lancamentos?livro=${other.book}`, "Livro não encontrado"],
    ]) {
      await page.goto(path);
      await expect(page.getByText(title), path).toBeVisible();
      await expect(page.getByText(other.mark), path).toHaveCount(0);
    }
  }
});

// An agency cannot register a property yet, so only two individual accounts can tell whose authorization, rental or development it is.
test("nobody changes or opens the authorization, the rental and the development of another account", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const elsewhere = await newContext();
  await signUpOwner(elsewhere, "Bruno");
  const own = await fillAccount(context, "Aurora");
  const other = await fillAccount(elsewhere, "Boreal");
  const listed = `/properties/${other.ids.properties}/authorizations`;
  const before = await get<Schemas["PropertyAuthorizationDto"][]>(elsewhere, listed);
  expect(before).toMatchObject([{ id: other.ids.authorizations, version: 1, file: { file_name: "autorizacao.pdf" } }]);

  const path = `${listed}/${other.ids.authorizations}`;
  for (const crossed of [path, `/properties/${own.ids.properties}/authorizations/${other.ids.authorizations}`]) {
    for (const [method, address, data] of authorizationWrites(crossed)) {
      expect((await call(context, method, address, data)).status, address).toBe(404);
    }
    expect((await sendAuthorizationFile(context, crossed)).status(), crossed).toBe(404);
  }
  expect(await get(elsewhere, listed)).toEqual(before);

  const rentals = `/properties/${other.ids.properties}/rentals`;
  const readRentals = () => Promise.all([
    "", ...["changes", "files", "month-control", "months", `months/${thisMonth}`, `months/${thisMonth}/changes`].map((part) => `/${other.ids.rentals}/${part}`),
  ].map((path) => get(elsewhere, `${rentals}${path}`)));
  const rented = await readRentals();
  for (const property of [other.ids.properties, own.ids.properties]) {
    const crossed = `/properties/${property}/rentals/${other.ids.rentals}`;
    for (const [method, address, data] of rentalWrites(crossed, other.ids)) {
      expect((await call(context, method, address, data)).status, `${method} ${address}`).toBe(404);
    }
    expect((await sendRentalFile(context, crossed)).status(), crossed).toBe(404);
  }
  expect(await readRentals()).toEqual(rented);

  const launched = `/developments/${other.ids.developments}`;
  const ofUnit = [`units/${other.ids.units}`, `units/${other.ids.units}/history`];
  const readLaunch = () =>
    Promise.all([launched, ...[`price-lists/${other.ids["price-lists"]}`, ...ofUnit].map((part) => `${launched}/${part}`)].map((path) => get(elsewhere, path)));
  const kept = unsigned(await readLaunch());
  for (const development of [other.ids.developments, own.ids.developments]) {
    for (const part of ofUnit) {
      expect((await call(context, "GET", `/developments/${development}/${part}`)).status, `GET ${development}/${part}`).toBe(404);
    }
    for (const [method, address, data] of launchWrites(`/developments/${development}`, other.ids)) {
      expect((await call(context, method, address, data)).status, `${method} ${address}`).toBe(404);
    }
  }
  expect(unsigned(await readLaunch())).toBe(kept);

  // The same requests are good ones for who has the authorization.
  const { url } = await send<{ url: string }>(elsewhere, "POST", `${path}/file/reveals`);
  expect((await elsewhere.request.get(url)).status()).toBe(200);
  expect((await sendAuthorizationFile(elsewhere, path)).ok()).toBe(true);
  await send(elsewhere, "POST", `${path}/ending`, { version: 2, last_day: today });
});

test("the link of the charge e-mail opens its account only after asking", async ({ page, context, newContext }) => {
  const ana = await signUpOwner(context, "Ana");
  const individual = (await activeId(context))!;
  const { body } = await postAgency(context, `Imobiliária ${ana.name}`, newCnpj());
  const link = `/financeiro/avisos?conta=${body.data.id}`;
  await page.goto(link);
  const question = page.getByRole("alertdialog", { name: `Abrir a conta ${body.data.name}?` });
  await question.getByRole("button", { name: "Ficar na conta atual" }).click();
  await expect(question).toHaveCount(0);
  expect(await activeId(context)).toBe(individual);
  await page.goto(link);
  await question.getByRole("button", { name: "Abrir a conta" }).click();
  await expect(switcher(page)).toHaveAccessibleName(new RegExp(`^Conta ativa: ${body.data.name},`));
  await expect(page).toHaveURL(/\/financeiro\/avisos$/);
  expect(await activeId(context)).toBe(body.data.id);

  // Another device starts with no account, and each session keeps its own.
  const elsewhere = await newContext();
  const other = await elsewhere.newPage();
  await signIn(other, ana);
  await expect(heading(other, "Escolha uma conta")).toBeVisible();
  expect((await call<Failure>(elsewhere, "GET", "/contacts")).body.error.code).toBe("workspace_choice_required");
  await inList(other, ana.account).click();
  await expect(switcher(other)).toHaveAccessibleName(new RegExp(`^Conta ativa: ${ana.account},`));
  expect(await activeId(elsewhere)).toBe(individual);
  expect(await activeId(context)).toBe(body.data.id);
});
