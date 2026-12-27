import { randomInt } from "node:crypto";
import { test as base, expect, type BrowserContext, type Page } from "@playwright/test";
import { waitsForWhatOpens } from "../e2e/just-opened";
import { openRecordRows } from "../e2e/record-rows";
import type { components } from "../lib/api/schema";
import { legalVersions } from "../lib/legal";
import { agencyApiUrl, authenticator, changeTeam, emailCode, emailLink, newCnpj, newCpf, resetLimits, webUrl, whatsAppCode } from "./stack";

export type Schemas = components["schemas"];
export type Person = { name: string; email: string; phone: string; password: string; cpf: string; account: string };

export function newPerson(name: string): Person {
  const id = randomInt(10_000_000, 100_000_000);
  return {
    name: `${name} Exemplo ${id}`,
    email: `${name.toLowerCase()}.${id}@example.com`,
    phone: `119${id}`,
    password: `Senha-longa-${id}!`,
    cpf: newCpf(),
    account: `Imóveis ${id}`,
  };
}

/** Fails a test whose pages broke the CSP or threw an error. */
export const test = base.extend<{ stack: void; newContext: () => Promise<BrowserContext> }>({
  stack: [
    async ({ context }, provide) => {
      resetLimits();
      const problems = watch(context);
      await openRecordRows(context);
      await provide();
      expect(problems).toEqual([]);
    },
    { auto: true },
  ],
  newContext: async ({ browser }, provide) => {
    const opened: { context: BrowserContext; problems: string[] }[] = [];
    await provide(async () => {
      const context = await browser.newContext();
      opened.push({ context, problems: watch(context) });
      await openRecordRows(context);
      return context;
    });
    for (const { context, problems } of opened) {
      await context.close();
      expect(problems).toEqual([]);
    }
  },
});
export { expect };

function watch(context: BrowserContext) {
  waitsForWhatOpens(context);
  const problems: string[] = [];
  context.on("weberror", (error) => problems.push(String(error.error())));
  context.on("console", (message) => {
    if (/content security policy/i.test(message.text())) problems.push(message.text());
  });
  return problems;
}

/** The account a page opened now would show, which every write must say. */
export async function shownAccount(context: BrowserContext): Promise<Record<string, string>> {
  const response = await context.request.fetch(`${webUrl}/api/me`);
  const account = response.ok() ? ((await response.json()) as Schemas["CurrentUserResponseBody"]).data.workspace : null;
  return account ? { "X-Workspace-Id": account.id } : {};
}

/** A request with the cookies of the context, as a same-origin page would send it. */
export async function call<Body = unknown>(context: BrowserContext, method: string, path: string, data?: unknown) {
  const headers = { Origin: webUrl, ...(method !== "GET" && (await shownAccount(context))) };
  const response = await context.request.fetch(`${webUrl}/api${path}`, { method, data, headers });
  const text = await response.text();
  return { status: response.status(), body: (text ? JSON.parse(text) : undefined) as Body };
}

async function ok<Body>(...request: Parameters<typeof call>) {
  const { status, body } = await call<Body>(...request);
  expect(status, `${request[1]} ${request[2]} ${JSON.stringify(body)}`).toBeLessThan(300);
  return body;
}

export const signUpBody = ({ name, email, phone, password }: Person) => ({
  name,
  email,
  phone,
  password,
  terms: true,
  terms_version: legalVersions[legalVersions.length - 1].number,
});

export async function signUp(context: BrowserContext, person: Person) {
  await ok(context, "POST", "/sign-ups", signUpBody(person));
  await ok(context, "POST", "/sign-ups/current/email/confirm", { code: await emailCode(person.email) });
  await ok(context, "POST", "/sign-ups/current/phone/confirm", { code: await whatsAppCode(person.phone) });
}

/** Someone with a finished sign-up and a workspace, signed in on this context. */
export async function signUpOwner(context: BrowserContext, name: string) {
  const person = newPerson(name);
  await signUp(context, person);
  await ok(context, "POST", "/workspaces", { name: person.account, document_type: "cpf", document: person.cpf });
  return person;
}

/** Asks the second API of the stack for an agency, the only one that creates them. */
export async function postAgency<Body = Schemas["WorkspaceResponse"]>(context: BrowserContext, name: string, document: string) {
  const response = await context.request.post(`${agencyApiUrl}/workspaces`, {
    headers: { Origin: webUrl },
    data: { kind: "agency", name, document_type: "cnpj", document },
  });
  return { status: response.status(), body: (await response.json()) as Body };
}

/** The same in an agency. */
export async function signUpAgency(context: BrowserContext, name: string) {
  const person = newPerson(name);
  await signUp(context, person);
  const cnpj = newCnpj();
  const { status, body } = await postAgency(context, person.account, cnpj);
  expect(status, JSON.stringify(body)).toBe(201);
  return { ...person, cnpj };
}

export const get = async <Data>(context: BrowserContext, path: string) =>
  (await ok<{ data: Data }>(context, "GET", path)).data;
export const send = async <Data>(...request: Parameters<typeof call>) => (await ok<{ data: Data } | undefined>(...request))?.data as Data;

/** Somebody with two steps, whom the script of the guide adds to the team. */
export async function joinTeam(context: BrowserContext) {
  const bruno = newPerson("Bruno");
  await signUp(context, bruno);
  const { secret } = await send<Schemas["TwoFactorSetupDto"]>(context, "POST", "/two-factor", { current_password: bruno.password });
  const nextCode = authenticator(secret);
  await send(context, "POST", "/two-factor/confirm", { code: await nextCode() });
  changeTeam("add", bruno.email);
  return { ...bruno, nextCode };
}

export async function changeMember(context: BrowserContext, id: string, change: Omit<Schemas["UpdateMemberBody"], "shown">) {
  const members = await get<Schemas["MemberDto"][]>(context, "/members?per_page=100");
  const { role, finance_granted } = members.find((member) => member.id === id)!;
  await send(context, "PATCH", `/members/${id}`, { ...change, shown: { role, finance_granted } });
}

export const auditRecords = (context: BrowserContext) =>
  get<Schemas["AuditRecordDto"][]>(context, "/audit-records?per_page=100");

export const button = (page: Page, name: string | RegExp) =>
  page.getByRole("button", { name, exact: true }).filter({ visible: true });
export const heading = (page: Page, name: string | RegExp, level = 1) =>
  page.getByRole("heading", { name, level, exact: true });

export async function fillSignUp(page: Page, person: Person) {
  await page.getByLabel("Nome completo").fill(person.name);
  await page.getByRole("textbox", { name: "E-mail", exact: true }).fill(person.email);
  await page.getByLabel("Celular com DDD").fill(person.phone);
  await page.getByLabel("Senha", { exact: true }).fill(person.password);
  await page.getByRole("checkbox", { name: /^Li e aceito/ }).check();
  await button(page, "Continuar").click();
  await expect(heading(page, "Confirme seu e-mail e seu celular")).toBeVisible();
}

export async function confirmBothChannels(page: Page, person: Person) {
  await page.getByLabel("Código do e-mail").fill(await emailCode(person.email));
  await page.keyboard.press("Enter");
  await expect(page.getByText("E-mail confirmado")).toBeVisible();
  await page.getByLabel("Código do celular").fill(await whatsAppCode(person.phone));
  await page.keyboard.press("Enter");
}

export async function signIn(page: Page, { email, password }: Pick<Person, "email" | "password">) {
  if (!new URL(page.url(), webUrl).pathname.startsWith("/entrar")) await page.goto("/entrar");
  await page.getByLabel("E-mail").fill(email);
  await page.getByLabel("Senha", { exact: true }).fill(password);
  await button(page, "Entrar").click();
}

/** Signs someone up on this context and puts them in the account of the owner, by the real invitation. */
export async function joinAccount(
  owner: BrowserContext,
  context: BrowserContext,
  name: string,
  role: Schemas["CreateInvitationBody"]["role"],
) {
  const person = newPerson(name);
  await signUp(context, person);
  await ok(owner, "POST", "/invitations", { email: person.email, role });
  const link = await emailLink(person.email, "Você recebeu um convite no Imobflix");
  const { id: invitation_id, rule } = await send<Schemas["OpenedInvitationDto"]>(context, "POST", "/opened-invitation", {
    token: new URL(link).hash.replace("#token=", ""),
  });
  await ok(context, "POST", "/opened-invitation/accept", {
    invitation_id,
    rule: rule && { accepted: true, ...rule },
  });
  return person;
}

export const newPhone = () => `119${randomInt(10_000_000, 100_000_000)}`;

export const region = (page: Page, name: string | RegExp) => page.getByRole("region", { name, exact: true });

export const address = {
  zip_code: "74000000",
  street: "Rua Inventada",
  number: "10",
  district: "Centro",
  city: "Goiânia",
  state: "GO",
};

/** Holds the card of a customer with the mouse over a stage; Fechado is past the edge at 1280px. */
export async function holdOver(page: Page, name: string, stage: string) {
  const handle = button(page, `Arrastar negócio de ${name}`);
  await handle.scrollIntoViewIfNeeded();
  const from = await handle.boundingBox();
  if (!from) throw new Error("no card");
  const y = from.y + from.height / 2;
  await page.mouse.move(from.x + from.width / 2, y);
  await page.mouse.down();
  await page.mouse.move(from.x + 40, y, { steps: 4 });
  if (stage === "Fechado") {
    await page.mouse.move(1270, y, { steps: 5 });
    await expect(heading(page, "Perdido", 2)).toBeInViewport({ ratio: 1 });
  }
  const column = await region(page, stage).boundingBox();
  if (!column) throw new Error("no column");
  await page.mouse.move(column.x + column.width / 2, column.y + 80, { steps: 8 });
}
