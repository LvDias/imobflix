import { randomUUID } from "node:crypto";
import type { BrowserContext, Page } from "@playwright/test";
import openapi from "../openapi.json" with { type: "json" };
import { createBook, createEntry } from "./finance";
import { agencyApiUrl, databaseDump, newCnpj, newCpf, takeMail, webUrl } from "./stack";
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
  signIn,
  signUpAgency,
  signUpOwner,
  test,
  type Schemas,
} from "./test";

type Me = Schemas["CurrentUserDto"];
type Failure = Schemas["ErrorBody"];

const today = new Intl.DateTimeFormat("en-CA", { timeZone: "America/Sao_Paulo" }).format(new Date());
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
  await expect.poll(async () => (await auditRecords(context)).some(({ entity }) => entity === "member")).toBe(true);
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

  await page.goto(/http:\/\/\S+#token=\S+/.exec(message)![0]);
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
  await button(lateTab, "Aceitar convite").click();
  await expect(button(lateTab, "Aceitar convite")).toHaveCount(0);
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

type Account = { id: string; name: string; mark: string; guest: string; ids: Record<string, string>; book: string };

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
  const ids = {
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
    invitations: await create("/invitations", { email: guest, role: "broker" }),
    members: member.id,
  };
  await send(context, "POST", `/deals/${deal}/checklist`, { text: `Item ${mark}` });
  const book = await createBook(context, `Livro ${mark}`, "business");
  const entry = await createEntry(context, book, { category: "Marketing", date: today, amount: 100, description: `Gasto ${mark}` });
  const charge = await create(`/finance/books/${book.id}/charges`, {
    action_id: randomUUID(), name: `Cobrança ${mark}`, payment_method: "pix", amount: 100, frequency: "monthly", due_day: 10, notice_day: 5,
    category: book.category("Marketing"), responsible: member.id, notify: true, paid_until: "2026-09-10",
  });
  await expect.poll(async () => (await auditRecords(context)).map(({ entity_id }) => entity_id), { timeout: 30_000 }).toContain(charge);
  const [record] = await auditRecords(context);
  return { id, name, mark, guest, book: book.id, ids: { ...ids, entries: entry.id, charges: charge, "audit-records": record.id } };
}

const ofThePerson = /^\/api\/(health|me|marketing-consent|opened-invitation|profile|sessions|sign-ups|two-factor)(\/|$)/;

/** Every reading of an account in the contract, with the records of the given one in the address. */
function readings({ ids, book }: Account) {
  const [year, month] = today.split("-").map(Number);
  const query = `year=${year}&month=${month}&view=to_review&kind=business&per_page=100&company_book=${book}&personal_book=${book}`;
  const missing: string[] = [];
  const found = Object.entries(openapi.paths).flatMap(([template, methods]) => {
    if (!("get" in methods) || ofThePerson.test(template)) return [];
    const known = Object.entries(ids).find(([kind]) => template.includes(`/${kind}/{id}`));
    const path = template.replace("/api", "").replace("{book_id}", book).replace("{id}", known?.[1] ?? "{id}");
    if (path.includes("{")) {
      missing.push(template);
      return [];
    }
    return [{ template, path: `${path}?${query}`, byAddress: template.includes("{") }];
  });
  return { found, missing };
}

async function readAll(context: BrowserContext, account: Account) {
  const { found } = readings(account);
  const answers = await Promise.all(found.map(({ path }) => call(context, "GET", path)));
  return Object.fromEntries(found.map(({ template }, index) => [template, answers[index]]));
}

test("nothing of one account shows or changes in another of the same person", async ({ page, context }) => {
  test.setTimeout(240_000);
  const ana = await signUpOwner(context, "Ana");
  const own = await fillAccount(context, "Aurora");
  const { body } = await postAgency(context, `Imobiliária ${ana.name}`, newCnpj());
  await open(context, body.data.id);
  const agency = await fillAccount(context, "Boreal");
  expect(readings(own).missing).toEqual([
    "/api/finance/books/{book_id}/cards/{id}/invoices/{closing_on}",
    "/api/finance/books/{book_id}/loans/{id}/payments",
    "/api/finance/books/{book_id}/statement-imports/{id}",
    "/api/finance/transfers/{id}",
  ]);
  const before: Record<string, unknown> = {};

  for (const [active, other] of [[own, agency], [agency, own]]) {
    await open(context, active.id);
    const answers = await readAll(context, active);
    before[active.id] = answers;
    const seen = JSON.stringify(answers);
    const strangers = [other.mark, other.mark.toLowerCase(), other.name, other.id, other.book, ...Object.values(other.ids)];
    for (const text of strangers) expect(seen.includes(text), `${text} in ${active.mark}`).toBe(false);
    // What was looked for is there when the account is the right one.
    for (const text of [active.mark, active.mark.toLowerCase(), active.book, ...Object.values(active.ids)]) {
      expect(seen.includes(text), `${text} of ${active.mark}`).toBe(true);
    }

    const byAddress = readings(other).found.filter((reading) => reading.byAddress);
    expect(byAddress.length).toBeGreaterThan(15);
    for (const { path } of byAddress) expect((await call(context, "GET", path)).status, `GET ${path}`).toBe(404);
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
      ["DELETE", `/invitations/${other.ids.invitations}`],
      ["PATCH", `/members/${other.ids.members}`, { role: "assistant" }],
      ["DELETE", `/finance/books/${other.book}/entries/${other.ids.entries}?version=1`],
    ];
    const answered = [];
    for (const [method, path, data] of writes) answered.push([method, path, (await call(context, method, path, data)).status]);
    expect(answered).toEqual(writes.map(([method, path]) => [method, path, 404]));

    // A page of the other account, which missed the switch.
    const late = { Origin: webUrl, "X-Workspace-Id": other.id };
    for (const { path } of readings(other).found) {
      const response = await context.request.get(`${webUrl}/api${path}`, { headers: late });
      expect([response.status(), ((await response.json()) as Failure).error.code], path).toEqual([409, "workspace_changed"]);
    }
    const saved = await context.request.post(`${webUrl}/api/contacts`, { headers: late, data: { name: "Perdido", whatsapp: newPhone() } });
    expect(saved.status()).toBe(409);
  }
  for (const account of [own, agency]) {
    await open(context, account.id);
    expect(await readAll(context, account), account.mark).toEqual(before[account.id]);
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
      ["/agenda", `Ligar ${active.mark}`],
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
    for (const path of [`/clientes/${other.ids.contacts}`, `/negocios/${other.ids.deals}`, `/financeiro/lancamentos?livro=${other.book}`]) {
      await page.goto(path);
      await expect(page.getByRole("main")).toContainText(/\S/);
      await page.waitForLoadState("networkidle");
      await expect(page.getByText(other.mark), path).toHaveCount(0);
    }
  }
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
