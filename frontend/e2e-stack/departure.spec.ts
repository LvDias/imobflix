import type { BrowserContext, Page } from "@playwright/test";
import { databaseDump, webUrl } from "./stack";
import { call, expect, get, heading, joinAccount, newPhone, region, send, shownAccount, signUpAgency, test, type Schemas } from "./test";

type Contact = Schemas["ContactDto"];
type Deal = Schemas["DealDto"];
type Preview = Schemas["DeparturePreviewDto"];

test.describe.configure({ timeout: 180_000 });

const mayBeMore = /Pode haver outros dados que você não via/;
const secret = "Cobertura do Caio";

const register = (context: BrowserContext, name: string, ownership: "me" | "agency") =>
  send<Contact>(context, "POST", "/contacts", { name, whatsapp: newPhone(), ownership });
const openDeal = async (context: BrowserContext, contact_id: string, property_title: string) =>
  (await send<{ id: string }>(context, "POST", "/deals", { contact_id, intent: "buy", property_title })).id;
const propose = (context: BrowserContext, deal_id: string) =>
  send(context, "POST", "/activities", { deal_id, kind: "proposal", occurred_at: new Date().toISOString(), text: "Proposta inventada" });

async function assign(owner: BrowserContext, id: string, assignee_ids: string[]) {
  const { version } = await get<Deal>(owner, `/deals/${id}`);
  await send(owner, "PATCH", `/deals/${id}`, { version, assignee_ids });
}

async function attach(context: BrowserContext, deal_id: string) {
  const response = await context.request.post(`${webUrl}/api/contact-documents?${new URLSearchParams({ kind: "contract", deal_id })}`, {
    headers: {
      Origin: webUrl,
      "X-File-Name": "arquivo-do-caio.pdf",
      "Content-Type": "application/octet-stream",
      ...(await shownAccount(context)),
    },
    data: Buffer.from("%PDF-1.7"),
  });
  expect(response.status(), await response.text()).toBe(201);
}

/** Everything of the account in the database but its sessions, which any request renews. */
const stored = (account: string) =>
  databaseDump()
    .split("\n")
    .filter((line) => line.includes(account) && !line.startsWith("INSERT INTO auth.sessions "))
    .sort();

/** The same once every event of the account was processed, which is when its audit records are written. */
async function settled(account: string) {
  let lines: string[] = [];
  const waiting = () => {
    // Every five minutes the API sends the e-mail of the notices, whoever looks at whatever.
    lines = stored(account).filter((line) => !line.startsWith("INSERT INTO customers.owner_notice_emails "));
    return lines.filter((line) => line.startsWith("INSERT INTO kernel.outbox ") && / NULL, \d+, '[^']+', (NULL|'.*'), NULL\);$/.test(line)).length;
  };
  await expect.poll(waiting).toBe(0);
  return lines;
}

/** What the screens of the departure send that is not a reading. */
function writesOf(page: Page) {
  const writes: string[] = [];
  page.on("request", (request) => {
    if (request.method() !== "GET") writes.push(`${request.method()} ${request.url()}`);
  });
  return writes;
}

test("a broker who leaves is told nothing of the deal that a colleague has with their customer", async ({ context, newContext }) => {
  await signUpAgency(context, "Ana");
  const [bruno, caio] = [await newContext(), await newContext()];
  const { name: brunoName } = await joinAccount(context, bruno, "Bruno", "broker");
  const { name: caioName } = await joinAccount(context, caio, "Caio", "broker");
  const members = await get<Schemas["MemberDto"][]>(context, "/members?per_page=100");
  const [brunoId, caioId] = [brunoName, caioName].map((name) => members.find((member) => member.name === name)!.id);
  const account = (await get<Schemas["CurrentUserDto"]>(context, "/me")).workspace!.id;

  // Bia goes, Beto is held by a proposal, and Berta, of the agency, stays.
  const bia = await register(bruno, "Bia Inventada", "me");
  const beto = await register(bruno, "Beto Inventado", "me");
  const berta = await register(context, "Berta da Casa", "agency");
  await send(context, "PUT", `/contacts/${berta.id}/assignee`, { version: berta.version, assignee_id: brunoId });
  await openDeal(bruno, bia.id, "Casa do Bruno");
  await propose(bruno, await openDeal(bruno, beto.id, "Sala do Bruno"));
  await openDeal(bruno, beto.id, "Loja do Bruno");
  await openDeal(bruno, berta.id, "Terreno do Bruno");

  const screen = await bruno.newPage();
  const writes = writesOf(screen);
  const main = screen.getByRole("main");
  const seenByBruno = async () => {
    const { version, ...preview } = await get<Preview>(bruno, "/departure-preview");
    expect(version).not.toBe("");
    const answers: Record<string, unknown> = { preview };
    for (const path of ["?group=goes", "?group=stays", "?group=goes&text=Bia", ...[bia, beto, berta].map(({ id }) => `/${id}`)]) {
      const { status, body } = await call(bruno, "GET", `/departure-preview/customers${path}`);
      answers[path] = { status, body };
    }

    await screen.goto("/configuracoes/membros/sair");
    // The lists are read only when their lines are opened.
    for (const name of ["Negócios retidos", "Clientes que vão com você", "Clientes que ficam"]) {
      await region(screen, name).getByRole("button", { expanded: false }).click();
    }
    await expect(region(screen, "Clientes que vão com você").getByRole("heading", { name: "Bia Inventada" })).toBeVisible();
    await expect(region(screen, "Clientes que ficam").getByRole("heading", { name: "Berta da Casa" })).toBeVisible();
    await expect(screen.getByText(mayBeMore)).toHaveCount(0);
    const page = await main.innerText();
    await screen.getByRole("button", { name: "Ver o que vai e o que fica de Bia Inventada" }).click();
    const sheet = screen.getByRole("dialog", { name: "O que vai e o que fica" });
    await expect(sheet.getByText(mayBeMore)).toHaveCount(1);
    return { answers, page, sheet: await sheet.innerText() };
  };
  const seenByAna = () => get<Preview>(context, `/departure-preview?member_id=${brunoId}`);

  const without = { bruno: await seenByBruno(), ana: await seenByAna() };

  await test.step("the colleague gets a deal with each of the three customers", async () => {
    for (const { id } of [bia, beto, berta]) {
      const deal = await openDeal(context, id, secret);
      await assign(context, deal, [caioId]);
      await propose(caio, deal);
      await attach(caio, deal);
      expect((await call(bruno, "GET", `/deals/${deal}`)).status).toBe(404);
      expect((await call(caio, "GET", `/deals/${deal}`)).status).toBe(200);
    }
  });

  const before = await settled(account);
  expect(before.filter((line) => line.includes(secret)).length).toBeGreaterThanOrEqual(3);
  const withDeal = { bruno: await seenByBruno(), ana: await seenByAna() };

  await test.step("nothing changes for who leaves, in the answers or on the screen", async () => {
    expect(withDeal.bruno).toEqual(without.bruno);
    for (const word of [secret, caioName, "arquivo-do-caio"]) expect(JSON.stringify(withDeal.bruno)).not.toContain(word);
    for (const id of [caioId, "00000000-0000-7000-8000-000000000000"]) {
      expect((await call(bruno, "GET", `/departure-preview?member_id=${id}`)).status).toBe(403);
    }
  });

  await test.step("the owner sees the deals of the colleague that leave with the customers", async () => {
    const [first, last] = [without.ana, withDeal.ana];
    expect([first.goes, last.goes]).toEqual([{ customers: 1, deals: 1 }, { customers: 1, deals: 2 }]);
    const waiting = ({ held_customers }: Preview) => held_customers.map(({ other_deals }) => other_deals.map(({ property_title }) => property_title));
    expect([waiting(first), waiting(last)]).toEqual([[["Loja do Bruno"]], [["Loja do Bruno", secret]]]);
    const owner = await context.newPage();
    const ownerWrites = writesOf(owner);
    await owner.goto(`/configuracoes/membros/${brunoId}/remover`);
    await expect(heading(owner, `Remover ${brunoName}`)).toBeVisible();
    await expect(owner.getByText(mayBeMore)).toHaveCount(0);
    await expect(owner.getByText("1 cliente e 2 negócios", { exact: true })).toBeVisible();
    await region(owner, "Negócios retidos").getByRole("button", { expanded: false }).click();
    const others = region(owner, "Negócios retidos").getByRole("list", {
      name: "Outros negócios de Beto Inventado, que também saem da imobiliária agora:",
    });
    await expect(others.getByRole("listitem")).toHaveText(["Loja do Bruno", secret]);
    expect(ownerWrites).toEqual([]);
  });

  expect(writes).toEqual([]);
  expect(await settled(account)).toEqual(before);
});
