import { randomUUID } from "node:crypto";
import type { BrowserContext, Page } from "@playwright/test";
import { createBook } from "./finance";
import { newCnpj, newCpf, webUrl } from "./stack";
import {
  address,
  button,
  call,
  changeMember,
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
  type Schemas,
} from "./test";

type Contact = Schemas["ContactDto"];
type Deal = Schemas["DealDto"];
type Failure = Schemas["ErrorBody"];
type Member = { context: BrowserContext; id: string; name: string };

test.describe.configure({ timeout: 180_000 });

const today = new Intl.DateTimeFormat("en-CA", { timeZone: "America/Sao_Paulo" }).format(new Date());
const cpf = (value: string) => ({ document: { type: "cpf", value } });
const digits = (text: string) => text.replace(/\D/g, "");

/** An agency with Ana, who owns it, Davi, who administers it, and the brokers Bruno and Caio. */
async function team(context: BrowserContext, newContext: () => Promise<BrowserContext>) {
  const owner = await signUpAgency(context, "Ana");
  const people = [{ context, name: owner.name }];
  for (const [name, role] of [["Davi", "admin"], ["Bruno", "broker"], ["Caio", "broker"]] as const) {
    const own = await newContext();
    people.push({ context: own, name: (await joinAccount(context, own, name, role)).name });
  }
  const members = await get<Schemas["MemberDto"][]>(context, "/members?per_page=100");
  const [ana, davi, bruno, caio] = people.map(
    (person): Member => ({ ...person, id: members.find(({ name }) => name === person.name)!.id }),
  );
  return { ana, davi, bruno, caio };
}

const register = ({ context }: Member, name: string, data: object = {}) =>
  send<Contact>(context, "POST", "/contacts", { name, whatsapp: newPhone(), ownership: "me", ...data });

const read = ({ context }: Member, id: string) => get<Contact>(context, `/contacts/${id}`);

async function change(member: Member, id: string, data: object) {
  const { version } = await read(member, id);
  return call<Failure>(member.context, "PATCH", `/contacts/${id}`, { version, ...data });
}

async function handOver(member: Member, id: string, to: Member | null) {
  const { version } = await read(member, id);
  return call<Failure>(member.context, "PUT", `/contacts/${id}/assignee`, { version, assignee_id: to?.id ?? null });
}

const schedule = ({ context, id }: Member, contactId: string, action: string) =>
  send<{ id: string }>(context, "POST", "/follow-ups", {
    action,
    due_on: today,
    due_time: "00:00",
    assignee_id: id,
    contact_id: contactId,
  });

async function sendFile({ context }: Member, target: { contact_id: string } | { deal_id: string }) {
  const query = new URLSearchParams({ kind: "contract", ...target });
  const response = await context.request.post(`${webUrl}/api/contact-documents?${query}`, {
    headers: {
      Origin: webUrl,
      "X-File-Name": "contrato.pdf",
      "Content-Type": "application/octet-stream",
      ...(await shownAccount(context)),
    },
    data: Buffer.from("%PDF-1.7"),
  });
  expect(response.status(), await response.text()).toBe(201);
  return ((await response.json()) as Schemas["ContactDocumentResponse"]).data.id;
}

const status = (page: Page, text: string) => page.getByRole("status").filter({ hasText: text });

test("the API the web uses still refuses to create an agency", async ({ context }) => {
  await signUpOwner(context, "Ana");
  const body = { kind: "agency", name: "Imobiliária Inventada", document_type: "cnpj", document: newCnpj() };
  const refused = await call<Failure>(context, "POST", "/workspaces", body);
  expect([refused.status, refused.body.error.code]).toEqual([403, "agency_unavailable"]);
  const me = await get<Schemas["CurrentUserDto"]>(context, "/me");
  expect(me.agency_creation_enabled).toBe(false);
  expect(me.workspaces?.map(({ kind }) => kind)).toEqual(["individual"]);
});

test("each broker sees only their own customers, in lists, counts, searches and by address", async ({
  context,
  newContext,
}) => {
  const { ana, davi, bruno, caio } = await team(context, newContext);
  const color = "blue";
  const label = await send<Schemas["LabelDto"]>(ana.context, "POST", "/labels", { name: "Etiqueta de todos", color });
  const [stage] = await get<Schemas["StageDto"][]>(ana.context, "/stages");
  const belongings = async (member: Member, name: string, data: { whatsapp: string; email: string; document: object }) => {
    const contact = await register(member, name, { ...data, rg: "1234567", ...address, birth_date: `1984${today.slice(4)}` });
    const deal = await send<{ id: string }>(member.context, "POST", "/deals", {
      contact_id: contact.id,
      intent: "buy",
      property_title: `Casa de ${name}`,
      value_cents: 30_000_000,
    });
    const at = `/deals/${deal.id}`;
    for (const path of [`/contacts/${contact.id}`, at]) await send(member.context, "PATCH", `${path}/labels`, { add: [label.id], remove: [] });
    const note = { contact_id: contact.id, kind: "note", occurred_at: "2026-01-02T12:00:00Z", text: `Nota de ${name}` };
    return {
      contact: contact.id,
      deal: deal.id,
      followUp: (await schedule(member, contact.id, `Ligar para ${name}`)).id,
      activity: (await send<{ id: string }>(member.context, "POST", "/activities", note)).id,
      item: (await send<{ id: string }>(member.context, "POST", `${at}/checklist`, { text: `Item de ${name}` })).id,
      lead: (await get<Deal>(member.context, at)).leads[0].id,
      file: await sendFile(member, { contact_id: contact.id }),
    };
  };
  const [document, whatsapp, email] = [newCpf(), newPhone(), "hidden@example.com"];
  const own = await belongings(caio, "Cliente do Caio", { ...cpf(newCpf()), whatsapp: newPhone(), email: "caio@example.com" });

  const searches: [string, string, object?][] = [
    ["GET", "/contacts"],
    ["GET", "/contacts?text=Cliente"],
    ["GET", "/contacts/birthdays"],
    ["POST", "/contacts/searches", { document }],
    ["POST", "/contacts/searches", { document_or_whatsapp: whatsapp }],
    ["POST", "/contacts/matches", { name: "Reservado do Bruno", whatsapp, email }],
    ["GET", "/deals"],
    ["GET", "/deals?property=Casa"],
    ["GET", "/deals/board"],
    ["GET", "/follow-ups"],
    ["GET", "/labels"],
  ];
  const answers = async ({ context }: Member) => {
    const found = [];
    for (const [method, path, body] of searches) {
      const answer = await call(context, method, path, body);
      expect(answer.status, path).toBe(200);
      found.push({ path, body: answer.body });
    }
    return found;
  };
  const alone = await answers(caio);
  const hidden = await belongings(bruno, "Cliente do Bruno", { ...cpf(document), whatsapp, email });

  await test.step("the API answers a colleague as if the customer did not exist", async () => {
    expect(await answers(caio)).toEqual(alone);
    // Every one of those questions finds something for who may see it, so the silence above means something.
    for (const member of [bruno, ana, davi]) {
      for (const [index, { path, body }] of (await answers(member)).entries()) {
        if (path === "/labels") expect(body, path).toMatchObject({ data: [member === bruno ? { contacts: 1, deals: 1 } : { contacts: 2, deals: 2 }] });
        else expect(JSON.stringify(body), path).toMatch(/do Bruno/);
        if (member !== bruno) expect(body, path).not.toEqual(alone[index].body);
      }
      const files = await get<Schemas["ContactDocumentDto"][]>(member.context, `/contact-documents?contact_id=${hidden.contact}`);
      expect(files.map(({ id }) => id)).toEqual([hidden.file]);
    }

    const note = { kind: "note", occurred_at: "2026-01-02T12:00:00Z", text: "x" };
    const task = { action: "x", due_on: today, assignee_id: caio.id };
    const { version, parties } = await get<Deal>(caio.context, `/deals/${own.deal}`);
    const [{ contact_id, role }] = parties;
    const routes = (ids: typeof hidden): [number, string, string, object?][] => {
      const contact = `/contacts/${ids.contact}`;
      const deal = `/deals/${ids.deal}`;
      return [
        [404, "GET", contact],
        [404, "GET", `${contact}/timeline`],
        [404, "GET", `${contact}/consents`],
        [403, "PUT", `${contact}/assignee`, { version: 1, assignee_id: caio.id }],
        [200, "GET", `/contact-documents?contact_id=${ids.contact}`],
        [200, "GET", `/deals?contact_id=${ids.contact}`],
        [200, "GET", `/follow-ups?contact_id=${ids.contact}`],
        [404, "GET", deal],
        [404, "GET", `${deal}/timeline`],
        [404, "GET", `${deal}/checklist`],
        [404, "POST", `${contact}/reveals`, { field: "document" }],
        [404, "PATCH", contact, { version: 1, notes: "Trocado" }],
        [404, "PATCH", `${contact}/labels`, { add: [], remove: [label.id] }],
        [404, "POST", `${contact}/restore-data`, { version: 1, block: "address" }],
        [404, "POST", `${contact}/merge`, { version: 1, other_id: own.contact, other_version: 1 }],
        [404, "POST", `/contacts/${own.contact}/merge`, { version: 1, other_id: ids.contact, other_version: 1 }],
        [404, "POST", `/contacts/${own.contact}/merge-comparison`, { version: 1, other_id: ids.contact, other_version: 1 }],
        [404, "PATCH", deal, { version: 1, description: "Trocado" }],
        [404, "PATCH", `${deal}/labels`, { add: [], remove: [label.id] }],
        [404, "POST", `${deal}/place`, { version: 1, stage_id: stage.id, place: "first" }],
        [404, "POST", `${deal}/lose`, { version: 1, reason: "price" }],
        [404, "POST", `${deal}/close`, { version: 1, sale_value_cents: 1, closed_on: today }],
        [404, "POST", `${deal}/reopen`, { version: 1, reason: "x", stage_id: stage.id }],
        [404, "DELETE", `${deal}/possible-duplicate`],
        [404, "POST", `${deal}/checklist`, { text: "x" }],
        [404, "PATCH", `${deal}/checklist/${ids.item}`, { version: 1, done: true }],
        [404, "DELETE", `${deal}/checklist/${ids.item}`],
        [404, "PATCH", `/leads/${ids.lead}`, { version: 1, message: "x" }],
        [404, "PUT", `/activities/${ids.activity}`, { version: 1, ...note }],
        [404, "DELETE", `/activities/${ids.activity}`],
        [404, "PUT", `/follow-ups/${ids.followUp}`, { ...task, contact_id: own.contact }],
        [404, "POST", `/follow-ups/${ids.followUp}/complete`, {}],
        [404, "DELETE", `/follow-ups/${ids.followUp}`],
        [404, "POST", `/contact-documents/${ids.file}/reveals`],
        [404, "DELETE", `/contact-documents/${ids.file}`],
        [422, "POST", "/deals", { contact_id: ids.contact, intent: "buy" }],
        [422, "POST", "/follow-ups", { ...task, contact_id: ids.contact }],
        [422, "POST", "/activities", { contact_id: ids.contact, ...note }],
        [422, "PATCH", `/deals/${own.deal}`, { version, parties: [{ contact_id, role }, { contact_id: ids.contact, role: "seller" }] }],
        [409, "POST", `/deals/${own.deal}/place`, { version, stage_id: stage.id, place: "after", after_deal_id: ids.deal }],
        [404, "DELETE", deal],
        [404, "DELETE", contact],
      ];
    };
    const [contact, deal, followUp, activity, item, lead, file] = Array.from({ length: 7 }, () => randomUUID());
    const absent = routes({ contact, deal, followUp, activity, item, lead, file });
    for (const [index, [expected, method, path, body]] of routes(hidden).entries()) {
      const answer = await call(caio.context, method, path, body);
      expect(answer.status, `${method} ${path}`).toBe(expected);
      const [, , nowhere, sample] = absent[index];
      expect(answer, `${method} ${path}`).toEqual(await call(caio.context, method, nowhere, sample));
      if (method === "GET") {
        for (const member of [bruno, davi]) expect((await call(member.context, method, path)).status, path).toBe(200);
      }
    }
    expect((await call(caio.context, "GET", "/contacts/ownership-reviews")).status).toBe(403);
    expect((await call(caio.context, "POST", `/contacts/${own.contact}/exports`)).status).toBe(403);
    expect((await read(bruno, hidden.contact)).notes ?? null).toBeNull();

    // The document of a colleague's customer is answered like one that nobody has, whoever brought the new one.
    for (const ownership of ["me", "agency"]) {
      const [taken, free] = await Promise.all(
        [document, newCpf()].map(async (value) => {
          const answer = await call<{ data: Partial<Contact> }>(caio.context, "POST", "/contacts", {
            name: "Mesmo documento", whatsapp: "+5562999990000", ownership, ...cpf(value),
          });
          return { ...answer, body: { ...answer.body.data, id: null, document: null } };
        }),
      );
      expect(taken.status, ownership).toBe(201);
      expect(taken, ownership).toEqual(free);
    }
  });

  await test.step("on the screens, a broker finds their customer and not the other", async () => {
    const page = await caio.context.newPage();
    await page.goto("/clientes");
    await expect(page.getByRole("link", { name: "Cliente do Caio", exact: true })).toBeVisible();
    await expect(page.getByText("Cliente do Bruno")).toHaveCount(0);
    await page.getByRole("searchbox").fill("do Bruno");
    await expect(status(page, "Nenhum cliente encontrado.")).toHaveCount(1);
    await page.goto("/negocios");
    await expect(region(page, "Novo").getByRole("link", { name: "Cliente do Caio", exact: true })).toBeVisible();
    await expect(page.getByText("Cliente do Bruno")).toHaveCount(0);
    await page.goto("/agenda?ver=follow-ups&responsavel=todos");
    await expect(page.getByText("Ligar para Cliente do Caio")).toBeVisible();
    // Of 00:00, so that its time has passed at any hour but the first minute of the day.
    await expect(heading(page, "Hoje (1)", 2)).toBeVisible();
    await expect(page.getByText("Passou da hora")).toBeVisible();
    await expect(page.getByText("Atrasado")).toHaveCount(0);
    await expect(page.getByText("Cliente do Bruno")).toHaveCount(0);
    await page.goto("/");
    await expect(page.getByText("Ligar para Cliente do Caio")).toBeVisible();
    await expect(page.getByText("Cliente do Bruno")).toHaveCount(0);
    await page.goto(`/clientes/${hidden.contact}`);
    await expect(heading(page, "Não encontramos este cliente")).toBeVisible();
    await page.goto(`/negocios/${hidden.deal}`);
    await expect(heading(page, "Não encontramos este negócio")).toBeVisible();
  });

  await test.step("owner and admin find both", async () => {
    for (const member of [ana, davi]) {
      const page = await member.context.newPage();
      await page.goto("/clientes");
      await expect(page.getByRole("link", { name: "Cliente do Caio", exact: true })).toBeVisible();
      await expect(page.getByRole("link", { name: "Cliente do Bruno", exact: true })).toBeVisible();
      await page.goto("/agenda?ver=follow-ups&responsavel=todos");
      await expect(heading(page, "Hoje (2)", 2)).toBeVisible();
    }
  });

  await test.step("the finances name the deal only to who sees it", async () => {
    expect((await call(caio.context, "GET", "/finance/commissions?view=to_review")).status).toBe(403);
    const book = await createBook(ana.context, "Empresa da Ana", "business");
    for (const { id } of [bruno, caio]) {
      await changeMember(ana.context, id, { role: "broker", finance_granted: true });
    }
    const [{ name, version: bookVersion }] = await get<Schemas["BookDto"][]>(ana.context, "/finance/books");
    const opened = { name, version: bookVersion, member_ids: [bruno.id, caio.id] };
    await send(ana.context, "PUT", `/finance/books/${book.id}`, opened);
    const { version } = await get<Deal>(bruno.context, `/deals/${hidden.deal}`);
    await send(bruno.context, "POST", `/deals/${hidden.deal}/close`, {
      version,
      property_title: "Casa de Cliente do Bruno",
      sale_value_cents: 30_000_000,
      fee: { amount_cents: 900_000 },
      closed_on: today,
    });
    const commissions = ({ context }: Member) => get<Schemas["CommissionDto"][]>(context, "/finance/commissions?view=to_review");
    await expect.poll(() => commissions(ana), { timeout: 30_000 }).toHaveLength(1);
    for (const member of [ana, bruno]) {
      expect((await commissions(member))[0].deal.buyer_name, member.name).toBe("Cliente do Bruno");
    }
    const [unnamed] = await commissions(caio);
    expect([unnamed.deal.buyer_name ?? null, unnamed.deal.property_title ?? null]).toEqual([null, null]);
    expect(JSON.stringify(await call(caio.context, "GET", "/finance/commissions?view=to_review"))).not.toContain("do Bruno");
  });
});

test("through a deal, a colleague gets the name and the WhatsApp of the customer, and only while in it", async ({
  context,
  newContext,
}) => {
  const { bruno, caio } = await team(context, newContext);
  // Both a valid CPF and a valid mobile, the only number that document_or_whatsapp compares with both.
  let document = newCpf();
  while (!/^[1-9]19/.test(document)) document = newCpf();
  const [whatsapp, email] = [newPhone(), "bia@example.com"];
  const birth_date = `1984${today.slice(4)}`;
  const contact = await register(bruno, "Bia Inventada", { ...cpf(document), whatsapp, email, birth_date, ...address });
  const file = await sendFile(bruno, { contact_id: contact.id });
  const { id } = await send<{ id: string }>(bruno.context, "POST", "/deals", {
    contact_id: contact.id,
    intent: "buy",
    property_title: "Casa Inventada",
    value_cents: 30_000_000,
  });
  const share = async (members: Member[]) => {
    const { version } = await get<Deal>(bruno.context, `/deals/${id}`);
    const assignee_ids = members.map(({ id }) => id);
    await send(bruno.context, "PATCH", `/deals/${id}`, { version, assignee_ids, fee: { amount_cents: 900_000 } });
  };
  await share([bruno, caio]);

  const [party] = (await get<Deal>(caio.context, `/deals/${id}`)).parties;
  expect(party).toMatchObject({ name: "Bia Inventada", whatsapp: contact.whatsapp, access: "deal" });
  const shown = JSON.stringify(await get(caio.context, `/deals/${id}`));
  for (const secret of [email, birth_date, address.street, address.zip_code]) expect(shown).not.toContain(secret);

  // The deal confirms no CPF, WhatsApp or birthday that somebody guesses.
  for (const [method, path, body] of [
    ["GET", "/contacts"],
    ["GET", "/contacts/birthdays"],
    ["POST", "/contacts/searches", { document }],
    ["POST", "/contacts/searches", { document_or_whatsapp: document }],
    ["POST", "/contacts/searches", { document_or_whatsapp: whatsapp }],
    ["POST", "/contacts/matches", { name: "Bia Inventada", whatsapp, email }],
    ["GET", `/contact-documents?contact_id=${contact.id}`],
  ] as const) {
    const found = async ({ context }: Member) => (await call<{ data: object[] }>(context, method, path, body)).body.data;
    expect(await found(caio), `${method} ${path}`).toEqual([]);
    expect(await found(bruno), `${method} ${path}`).toHaveLength(1);
  }
  for (const [method, path, body] of [
    ["GET", ""],
    ["GET", "/timeline"],
    ["POST", "/reveals", { field: "document" }],
    ["PATCH", "", { version: contact.version, notes: "Trocado" }],
    ["DELETE", ""],
  ] as const) {
    expect((await call(caio.context, method, `/contacts/${contact.id}${path}`, body)).status, `${method} ${path}`).toBe(404);
  }
  expect((await call(caio.context, "POST", `/contact-documents/${file}/reveals`)).status).toBe(404);
  const ofDeal = await sendFile(bruno, { deal_id: id });
  for (const { context, name } of [bruno, caio]) {
    const files = await get<Schemas["ContactDocumentDto"][]>(context, `/contact-documents?deal_id=${id}`);
    expect(files.map(({ id }) => id), name).toEqual([ofDeal]);
    expect((await call(context, "POST", `/contact-documents/${ofDeal}/reveals`)).status, name).toBe(200);
  }

  const page = await caio.context.newPage();
  await page.goto(`/negocios/${id}`);
  await expect(heading(page, "Bia Inventada")).toBeVisible();
  await button(page, "Falta 1 item para fechar").click();
  await expect(page.getByText("Falta dado do cliente. Fale com quem o atende.").first()).toBeVisible();
  await expect(page.getByText(/CPF ou CNPJ/)).toHaveCount(0);
  // The number comes with the deal, and the page of the customer does not.
  // Only at the top: Bia is the main customer.
  await expect(page.getByRole("link", { name: /^Escrever no WhatsApp: Bia Inventada/ })).toHaveCount(1);
  await expect(page.locator(`a[href*="/clientes/${contact.id}"]`)).toHaveCount(0);
  await page.goto(`/clientes/${contact.id}`);
  await expect(heading(page, "Não encontramos este cliente")).toBeVisible();

  await share([bruno]);
  await page.goto(`/negocios/${id}`);
  await expect(heading(page, "Não encontramos este negócio")).toBeVisible();
});

test("a colleague closes the deal only after who attends the customer fills in the CPF, and is never told it was that", async ({
  context,
  newContext,
}) => {
  const { bruno, caio } = await team(context, newContext);
  const contact = await register(bruno, "Beto Inventado", { rg: "1234567", ...address });
  const { id, version } = await send<Deal>(bruno.context, "POST", "/deals", {
    contact_id: contact.id,
    intent: "buy",
    property_title: "Casa Inventada",
    value_cents: 30_000_000,
  });
  await send(bruno.context, "PATCH", `/deals/${id}`, { version, assignee_ids: [bruno.id, caio.id] });
  const lacking = async ({ context }: Member) => (await get<Deal>(context, `/deals/${id}`)).missing?.contacts.map(({ fields }) => fields);
  expect(await lacking(bruno)).toEqual([["document"]]);
  expect(await lacking(caio)).toEqual([["restricted"]]);

  const page = await caio.context.newPage();
  const answers: Promise<string>[] = [];
  page.on("response", (response) => {
    if (new URL(response.url()).pathname.startsWith("/api/")) answers.push(response.text().catch(() => ""));
  });
  const sheet = page.getByRole("dialog");
  const close = sheet.getByRole("button", { name: "Fechar negócio" });
  await page.goto(`/negocios/${id}`);
  await button(page, "Fechar negócio").click();
  await expect(sheet.getByText("Falta dado do cliente. Fale com quem o atende.")).toBeVisible();
  await sheet.getByLabel("Honorários em reais").fill("9.100,00");
  await close.click();
  await expect(sheet.getByText("Falta 1 item para fechar.")).toBeVisible();
  await expect(sheet.getByText(/CPF|CNPJ|RG|Endereço/)).toHaveCount(0);
  const direct = { property_title: "Casa Inventada", sale_value_cents: 30_000_000, fee: { amount_cents: 910_000 }, closed_on: today };
  const refused = await call<Schemas["CloseDealErrorBody"]>(caio.context, "POST", `/deals/${id}/close`, {
    ...direct,
    version: (await get<Deal>(caio.context, `/deals/${id}`)).version,
  });
  expect(refused.status).toBe(422);
  expect(refused.body.error.missing?.contacts.map(({ fields }) => fields)).toEqual([["restricted"]]);
  const bodies = await Promise.all(answers);
  expect(bodies.some((body) => body.includes('"restricted"'))).toBe(true);
  for (const body of bodies) expect(body).not.toMatch(/"fields":\[[^\]]*"(document|rg|address|street|zip_code)"/);

  expect((await change(bruno, contact.id, cpf(newCpf()))).status).toBe(200);
  await close.click();
  await expect(sheet.getByText("Falta dado do cliente. Fale com quem o atende.")).toHaveCount(0);
  await expect(sheet.getByLabel("Honorários em reais")).toHaveValue("9.100,00");
  await close.click();
  await expect(page.getByText(/^Negócio fechado em /)).toBeVisible();
});

test("a broker merges two customers they brought, and none of somebody else", async ({ context, newContext }) => {
  const { ana, bruno, caio } = await team(context, newContext);
  const kept = await register(bruno, "Bia Inventada");
  const repeated = await register(bruno, "Beatriz Repetida", { profession: "Arquiteta" });
  const colleague = await register(caio, "Bianca do Caio");
  const house = await register(ana, "Berta da Casa", { ownership: "agency" });
  expect((await handOver(ana, house.id, bruno)).status).toBe(200);

  const page = await bruno.context.newPage();
  const sheet = page.getByRole("dialog", { name: "Unir cadastros" });
  const open = async () => {
    await page.goto(`/clientes/${kept.id}`);
    await button(page, "Unir com outro cadastro").click();
    await expect(sheet.getByText("Só dá para unir clientes que você trouxe.")).toBeVisible();
  };

  await test.step("the customer of a colleague is not found, and the API says it does not exist", async () => {
    await open();
    await sheet.getByRole("searchbox").fill("Bianca");
    await expect(sheet.getByText("Nenhum cliente encontrado.")).toBeVisible();
    const merge = (other_id: string) =>
      call<Failure>(bruno.context, "POST", `/contacts/${kept.id}/merge`, { version: kept.version, other_id, other_version: 1 });
    const real = await merge(colleague.id);
    expect(real.status).toBe(404);
    expect(real).toEqual(await merge(randomUUID()));
  });

  await test.step("one they only attend has another origin", async () => {
    await sheet.getByRole("searchbox").fill("Berta");
    await sheet.getByRole("button", { name: /^Berta da Casa/ }).click();
    await expect(sheet.getByText("Estes cadastros têm origens diferentes e não podem ser unidos.")).toBeVisible();
    await expect(sheet.getByText("Berta da Casa: da imobiliária.")).toBeVisible();
    const { version } = await read(bruno, house.id);
    const body = { version: kept.version, other_id: house.id, other_version: version };
    const refused = await call<Failure>(bruno.context, "POST", `/contacts/${kept.id}/merge`, body);
    expect([refused.status, refused.body.error.code, refused.body.error.message]).toEqual([
      409,
      "refused",
      "Só dá para unir cadastros trazidos pela mesma pessoa, ou os dois da imobiliária. Mantenha os dois.",
    ]);
    await page.goto(`/clientes/${house.id}`);
    await expect(region(page, "Atendimento")).toBeVisible();
    await expect(button(page, "Unir com outro cadastro")).toHaveCount(0);
  });

  await test.step("two of their own become one, with what both had", async () => {
    await open();
    await sheet.getByRole("searchbox").fill("Beatriz");
    await sheet.getByRole("button", { name: /^Beatriz Repetida/ }).click();
    await sheet.getByRole("button", { name: "Unir cadastros" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Unir cadastros" }).click();
    await expect(page.getByText("Cadastros unidos.")).toBeVisible();
    await expect(region(page, "Sobre a pessoa").getByText("Arquiteta")).toBeVisible();
    expect((await call(bruno.context, "GET", `/contacts/${repeated.id}`)).status).toBe(404);
    const left = await get<Contact[]>(bruno.context, "/contacts");
    expect(left.map(({ name }) => name).sort()).toEqual(["Berta da Casa", "Bia Inventada"]);
    expect((await read(caio, colleague.id)).name).toBe("Bianca do Caio");
  });
});

test("who brought the customer goes back to their CPF, and the one on screen is hidden again", async ({
  context,
  newContext,
}) => {
  const { ana, davi, bruno, caio } = await team(context, newContext);
  const [mine, theirs] = [newCpf(), newCpf()];
  const { id } = await register(bruno, "Bia Inventada", cpf(mine));
  expect((await handOver(ana, id, caio)).status).toBe(200);
  expect((await change(davi, id, cpf(theirs))).status).toBe(200);

  // Someone who only attends the customer is not told and cannot go back.
  const { version, origin } = await read(caio, id);
  expect(origin?.changed_by_others).toEqual([]);
  const none = await call<Failure>(caio.context, "POST", `/contacts/${id}/restore-data`, { version, block: "document" });
  expect([none.status, none.body.error.message]).toEqual([409, "Não há um valor seu para voltar neste dado."]);

  const page = await bruno.context.newPage();
  await page.goto(`/clientes/${id}`);
  const field = page.getByRole("group", { name: "CPF", exact: true });
  const shown = async () => digits(await field.innerText());
  await button(page, "Mostrar CPF").click();
  await expect.poll(shown).toContain(theirs);

  await button(page, "Voltar ao meu valor: o CPF").click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Voltar ao meu valor" }).click();
  await expect(page.getByText("Seu valor voltou.")).toBeVisible();
  await expect(button(page, "Mostrar CPF")).toBeVisible();
  expect(await shown()).not.toContain(theirs);
  await expect(button(page, "Voltar ao meu valor: o CPF")).toHaveCount(0);
  await button(page, "Mostrar CPF").click();
  await expect.poll(shown).toContain(mine);

  const revealed = await call(ana.context, "POST", `/contacts/${id}/reveals`, { field: "document" });
  expect(digits(JSON.stringify(revealed.body))).toContain(mine);
});

test("the person in charge changes while the one before has the record open", async ({ context, newContext }) => {
  const { ana, davi, bruno, caio } = await team(context, newContext);
  const { id } = await register(ana, "Bia Inventada", { ownership: "agency", ...cpf(newCpf()) });
  expect((await handOver(ana, id, bruno)).status).toBe(200);
  await schedule(bruno, id, "Ligar para a Bia");

  const before = await bruno.context.newPage();
  const editing = before.getByRole("dialog", { name: "Editar Contato" });
  await before.goto(`/clientes/${id}`);
  await button(before, "Editar Contato").click();
  await editing.getByLabel("Nome").fill("Nome trocado por quem saiu");

  const page = await davi.context.newPage();
  const sheet = page.getByRole("dialog", { name: "Trocar responsável" });
  await test.step("an admin sees who loses and who gains before saving", async () => {
    await page.goto(`/clientes/${id}`);
    await button(page, "Trocar responsável").click();
    await sheet.getByRole("radio", { name: caio.name }).click();
    await expect(sheet.getByText(`${bruno.name} deixa de ver este cliente.`)).toBeVisible();
    await expect(sheet.getByText(`${caio.name} passa a ver o cadastro.`)).toBeVisible();
    await sheet.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Responsável alterado.")).toBeVisible();
    await expect(region(page, "Atendimento").getByText(caio.name)).toBeVisible();
  });

  await test.step("the open form of who lost access saves nothing, and the record leaves the screen", async () => {
    await editing.getByRole("button", { name: "Salvar" }).click();
    await expect(heading(before, "Não encontramos este cliente")).toBeVisible();
    await expect(before.getByText("Bia Inventada")).toHaveCount(0);
    expect((await read(caio, id)).name).toBe("Bia Inventada");
    expect((await call(bruno.context, "POST", `/contacts/${id}/reveals`, { field: "document" })).status).toBe(404);
    await before.goto("/agenda?ver=follow-ups");
    await expect(before.getByText("Comece pelo primeiro cliente", { exact: true })).toBeVisible();
  });

  await test.step("the follow-up waits for somebody who sees the customer", async () => {
    await page.goto("/agenda?ver=follow-ups&responsavel=sem-responsavel");
    await expect(page.getByText(/^Estes follow-ups eram de quem saiu da conta ou deixou de ver o cliente ou o negócio\./)).toBeVisible();
    await button(page, "Editar: Ligar para a Bia").click();
    const edit = page.getByRole("dialog", { name: "Editar follow-up" });
    await expect(edit.getByRole("radio", { name: "Sem responsável" })).toBeChecked();
    await edit.getByLabel("O que fazer?").fill("Ligar cedo para a Bia");
    await edit.getByRole("button", { name: "Salvar" }).click();
    await expect(edit).toHaveCount(0);
    const [orphan] = await get<Schemas["FollowUpDto"][]>(ana.context, "/follow-ups?assignee=nobody");
    expect([orphan.action, orphan.assignee ?? null]).toEqual(["Ligar cedo para a Bia", null]);
    await button(page, "Passar para…: Ligar cedo para a Bia").click();
    const passing = page.getByRole("dialog");
    await passing.getByRole("radio", { name: bruno.name }).click();
    await passing.getByRole("button", { name: "Salvar" }).click();
    await expect(passing.getByText("Esta pessoa não vê este cliente. Escolha outra.")).toBeVisible();
    await passing.getByRole("radio", { name: caio.name }).click();
    await passing.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText(`Follow-up passado para ${caio.name}.`)).toBeVisible();
    const [followUp] = await get<Schemas["FollowUpDto"][]>(caio.context, "/follow-ups");
    expect([followUp.action, followUp.assignee?.id]).toEqual(["Ligar cedo para a Bia", caio.id]);
  });
});

test("a broker says who brought each new customer, and the owner reviews what they brought", async ({
  context,
  newContext,
}) => {
  const { ana, bruno } = await team(context, newContext);
  const whatsapp = newPhone();
  await register(ana, "Berta da Casa", { ownership: "agency", whatsapp });
  const page = await bruno.context.newPage();
  const sheet = page.getByRole("dialog");
  const missing = "Diga quem trouxe este cliente.";
  const people: [string, string, string?][] = [
    ["Pelo cadastro", "Eu trouxe", whatsapp],
    ["Pelo quadro", "A imobiliária entregou"],
    ["Pelo negócio", "Eu trouxe"],
    ["Pelo participante", "A imobiliária entregou"],
  ];

  async function fillIn(form: typeof sheet, [name, choice, phone = newPhone()]: (typeof people)[number], save: string) {
    await form.getByLabel("Nome", { exact: true }).fill(name);
    await form.getByLabel("WhatsApp", { exact: true }).fill(phone);
    await form.getByRole("button", { name: save, exact: true }).click();
    await expect(form.getByText(missing)).toBeVisible();
    await expect(form.getByRole("radio", { checked: true, name: /trouxe|entregou/ })).toHaveCount(0);
    await form.getByRole("radio", { name: choice }).click();
    await form.getByRole("button", { name: save, exact: true }).click();
  }
  const newCustomer = async () => {
    await sheet.getByRole("searchbox").fill("Ninguém ainda");
    await sheet.getByRole("button", { name: "Cadastrar novo cliente" }).click();
  };

  await test.step("in the four places that register a customer", async () => {
    await page.goto("/clientes");
    await button(page, "Novo cliente").first().click();
    // The agency has this WhatsApp, and the broker is not told: no "Esta pessoa já está cadastrada?" stops the saving.
    await fillIn(sheet, people[0], "Salvar");
    await expect(heading(page, "Pelo cadastro")).toBeVisible();

    await page.goto("/negocios");
    await button(page, "Adicionar negócio em Novo").first().click();
    await fillIn(page.getByRole("form", { name: "Adicionar negócio em Novo" }), people[1], "Adicionar");
    await expect(region(page, "Novo").getByRole("link", { name: "Pelo quadro" })).toBeVisible();

    await page.goto("/negocios?novo=1");
    await newCustomer();
    await sheet.getByRole("radio", { name: "Comprar" }).click();
    await fillIn(sheet, people[2], "Salvar");
    await expect(page.getByText("Negócio criado.")).toBeVisible();

    await page.goto("/negocios");
    await region(page, "Novo").getByRole("link", { name: "Pelo negócio" }).click();
    await button(page, "Adicionar participante").click();
    await newCustomer();
    await fillIn(sheet, people[3], "Salvar");
    await expect(page.getByText("Dados salvos.")).toBeVisible();
  });

  await test.step("each choice is what the account keeps", async () => {
    const saved = await get<Contact[]>(bruno.context, "/contacts");
    expect(saved.map(({ name }) => name).sort()).toEqual(people.map(([name]) => name).sort());
    for (const { id, name } of saved) {
      const { origin } = await read(ana, id);
      const isMine = people.find((person) => person[0] === name)![1] === "Eu trouxe";
      expect([origin?.owner_id ?? null, origin?.assignee_id], name).toEqual([isMine ? bruno.id : null, bruno.id]);
    }
    const silent = await call<Failure>(bruno.context, "POST", "/contacts", { name: "Sem origem", whatsapp: newPhone() });
    expect([silent.status, silent.body.error.field]).toEqual([422, "ownership"]);
  });

  await test.step("the owner reviews the two, one of them marked as repeated", async () => {
    const review = await ana.context.newPage();
    await review.goto("/clientes");
    await review.getByRole("link", { name: "Revisar quem trouxe (2)" }).click();
    await expect(heading(review, "Quem trouxe: revisar")).toBeVisible();
    await expect(review.getByText("Parece repetido")).toHaveCount(1);
    await expect(review.getByRole("link", { name: "Ver o cadastro anterior, parecido com Pelo cadastro" })).toBeVisible();
    await expect(review.getByRole("cell", { name: "Sem repetição" })).toHaveCount(1);
    for (const name of ["Pelo cadastro", "Pelo negócio"]) {
      await button(review, `Marcar como revisado: ${name}`).click();
      await expect(button(review, `Marcar como revisado: ${name}`)).toHaveCount(0);
    }
    await expect(review.getByText("Nada para revisar")).toBeVisible();
    await review.goto("/clientes");
    await expect(review.getByRole("link", { name: "Pelo cadastro", exact: true })).toBeVisible();
    await expect(review.getByRole("link", { name: /^Revisar quem trouxe/ })).toHaveCount(0);

    await page.goto("/clientes/revisar");
    await expect(page.getByText("Acesso não permitido")).toBeVisible();
  });
});

test("nobody empties what the broker brought just before a departure, nor gives one CPF twice to a person", async ({
  context,
  newContext,
}) => {
  const { ana, davi, bruno, caio } = await team(context, newContext);
  const document = newCpf();
  const { id } = await register(bruno, "Bia Inventada", { ...cpf(document), rg: "1234567", profession: "Arquiteta", ...address });
  expect((await handOver(ana, id, caio)).status).toBe(200);
  const file = await sendFile(bruno, { contact_id: id });
  const noAddress = Object.fromEntries(Object.keys(address).map((key) => [key, null]));
  const page = await ana.context.newPage();
  const protectedData = "Quem trouxe este cliente preencheu este dado. Só essa pessoa pode apagar; você pode corrigir.";
  const protectedDocument = "Só quem trouxe o cliente, o titular ou um administrador preenche o CPF ou CNPJ.";

  await test.step("owner, admin and the colleague in charge are refused, block by block", async () => {
    for (const member of [ana, davi, caio]) {
      for (const emptied of [{ document: null }, { rg: null }, { profession: null }, noAddress]) {
        const refused = await change(member, id, emptied);
        const why = `${member.name} ${JSON.stringify(emptied)}`;
        const message = member === caio && "document" in emptied ? protectedDocument : protectedData;
        expect([refused.status, refused.body.error.message], why).toEqual([409, message]);
      }
      const kept = await call<Failure>(member.context, "DELETE", `/contact-documents/${file}`);
      const message = "Quem trouxe este cliente enviou este arquivo. Só essa pessoa pode remover.";
      expect([kept.status, kept.body.error.message], member.name).toEqual([409, message]);
    }
    const revealed = await call(bruno.context, "POST", `/contacts/${id}/reveals`, { field: "document" });
    expect(digits(JSON.stringify(revealed.body))).toContain(document);
    expect(await read(bruno, id)).toMatchObject({ profession: "Arquiteta", street: address.street });
  });

  await test.step("the screen says why, and who brought the customer can", async () => {
    await page.goto(`/clientes/${id}`);
    await button(page, "Editar Sobre a pessoa").click();
    const sheet = page.getByRole("dialog", { name: "Editar Sobre a pessoa" });
    await sheet.getByLabel("Profissão (opcional)").fill("");
    await sheet.getByRole("button", { name: "Salvar" }).click();
    await expect(sheet.getByText(protectedData)).toBeVisible();
    expect((await change(bruno, id, { profession: null })).status).toBe(200);
    expect((await call(bruno.context, "DELETE", `/contact-documents/${file}`)).status).toBeLessThan(300);
  });

  await test.step("a person who already attends the same CPF does not get the second record", async () => {
    const repeated = newCpf();
    const first = await register(ana, "Berta da Casa", { ownership: "agency", ...cpf(repeated) });
    expect((await handOver(ana, first.id, caio)).status).toBe(200);
    const second = await register(ana, "Berta Repetida", { ownership: "agency", ...cpf(repeated) });
    await page.goto(`/clientes/${second.id}`);
    await button(page, "Trocar responsável").click();
    const sheet = page.getByRole("dialog", { name: "Trocar responsável" });
    await sheet.getByRole("radio", { name: caio.name }).click();
    await sheet.getByRole("button", { name: "Salvar" }).click();
    await expect(sheet.getByText("Esta pessoa já atende outro cadastro com este documento. Una os dois cadastros antes de trocar o responsável.")).toBeVisible();
    expect((await read(ana, second.id)).origin?.assignee_id).toBe(ana.id);
    await button(page, "Ver cadastro repetido").click();
    await expect(heading(page, "Cadastro repetido", 2)).toBeFocused();
    await expect(button(page, "Unir cadastros com Berta da Casa")).toBeVisible();
  });
});

test("an individual account sees no ownership, and its broker sees every customer", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const broker = await newContext();
  await joinAccount(context, broker, "Bruno", "broker");
  const contact = await send<Contact>(context, "POST", "/contacts", { name: "Bia Inventada", whatsapp: newPhone(), ...cpf(newCpf()) });
  expect(contact).not.toHaveProperty("origin");
  const refused = await call<Failure>(context, "POST", "/contacts", { name: "Com origem", whatsapp: newPhone(), ownership: "me" });
  expect([refused.status, refused.body.error.field]).toEqual([422, "ownership"]);

  for (const member of [context, broker]) {
    const page = await member.newPage();
    await page.goto("/clientes");
    await page.getByRole("link", { name: "Bia Inventada", exact: true }).click();
    await expect(region(page, "Contato")).toBeVisible();
    await expect(region(page, "Atendimento")).toHaveCount(0);
    const asked: string[] = [];
    page.on("request", (request) => asked.push(new URL(request.url()).pathname));
    await page.reload({ waitUntil: "networkidle" });
    await expect(region(page, "Contato")).toBeVisible();
    expect(asked).toContain(`/api/contacts/${contact.id}`);
    expect(asked).not.toContain("/api/members");
    page.removeAllListeners("request");
    await page.goto("/clientes?novo=1");
    const form = page.getByRole("dialog", { name: "Novo cliente" });
    await expect(form.getByLabel("Nome", { exact: true })).toBeVisible();
    await expect(form.getByText("Quem trouxe este cliente?")).toHaveCount(0);
    await page.goto("/clientes/revisar");
    await expect(page.getByText("Acesso não permitido")).toBeVisible();
  }
});
