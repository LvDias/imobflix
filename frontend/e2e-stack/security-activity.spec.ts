import { readdirSync } from "node:fs";
import { join } from "node:path";
import type { BrowserContext, Page } from "@playwright/test";
import { databaseDump, newCnpj, newCpf, serviceLogs } from "./stack";
import { openSecurityRow } from "../e2e/security-rows";
import {
  auditRecords,
  button,
  call,
  expect,
  get,
  heading,
  joinAccount,
  newPerson,
  postAgency,
  region,
  send,
  signIn,
  signUp,
  signUpOwner,
  test,
  type Person,
  type Schemas,
} from "./test";

type SecurityEvent = Schemas["SecurityEventDto"];

const activityPath = "/configuracoes/seguranca/atividade";
const settings = join(__dirname, "../app/(app)/configuracoes");

const events = (context: BrowserContext, query = "") =>
  get<SecurityEvent[]>(context, `/me/security-events?per_page=100${query}`);
const kinds = async (context: BrowserContext) => (await events(context)).map(({ event }) => event as string);
const idOf = async (context: BrowserContext) => (await get<{ id: string }>(context, "/me")).id;
const link = (page: Page, name: string) => page.getByRole("link", { name, exact: true });
const rows = (page: Page) => region(page, "Atividades").getByRole("listitem");

async function openOnAnotherDevice(newContext: () => Promise<BrowserContext>, { email, password }: Person) {
  const context = await newContext();
  await send(context, "POST", "/sign-in", { email, password });
  return context;
}

const linesOf = (tables: RegExp, personId: string) =>
  databaseDump().split("\n").filter((line) => tables.test(line) && line.includes(personId));

/** The events of accounts that name a person. One goes from the outbox to the audit with its id, so it counts once. */
function inAccounts(personId: string) {
  const ids = linesOf(/^INSERT INTO (kernel\.outbox|audit\.records) /, personId).map((line) => {
    const [first, second] = line.match(/'[0-9a-f-]{36}'/g) ?? [];
    return line.startsWith("INSERT INTO audit.") ? second : first;
  });
  return [...new Set(ids)].toSorted();
}

const people = {
  "no account": signUp,
  "an account": (context: BrowserContext, person: Person) => signUpOwner(context, person.name.split(" ")[0]),
  "several accounts and none active": async (context: BrowserContext, person: Person) => {
    const ana = await signUpOwner(context, person.name.split(" ")[0]);
    const { status, body } = await postAgency(context, "Imobiliária Inventada", newCnpj());
    expect(status, JSON.stringify(body)).toBe(201);
    // A new session of who has several accounts starts with none.
    await send(context, "POST", "/sign-out");
    await send(context, "POST", "/sign-in", { email: ana.email, password: ana.password });
    expect(await get(context, "/me")).toMatchObject({ workspace: null, workspaces: [{}, {}] });
    return ana;
  },
};

async function register(who: keyof typeof people, context: BrowserContext) {
  const person = newPerson("Ana");
  return (await people[who](context, person)) ?? person;
}

for (const who of ["no account", "an account", "several accounts and none active"] as const) {
  test(`with ${who}, a changed password ends the other session and only the person's record says so`, async ({
    page,
    context,
    newContext,
  }) => {
    const ana = await register(who, context);
    const id = await idOf(context);
    const already = await events(context);
    const other = await openOnAnotherDevice(newContext, ana);
    const before = inAccounts(id);
    // With an account the creation of it is there, so the search does find this person.
    expect(before.length > 0).toBe(who !== "no account");
    const password = "Outra-senha-longa-2!";

    if (who !== "an account") {
      await page.goto("/");
      if (who === "no account") await expect(page).toHaveURL("/criar-conta");
      else await expect(heading(page, "Escolha uma conta")).toBeVisible();
      await link(page, "Segurança do seu acesso").click();
      await expect(heading(page, "Segurança")).toBeVisible();
      await expect(page.getByRole("navigation")).toHaveCount(0);
      await link(page, "Ver atividade").click();
      await expect(rows(page)).toHaveCount(already.length + 1);
      await link(page, "Alterar senha").click();
      await expect(heading(page, "Senha", 2)).toBeFocused();
    } else await page.goto("/configuracoes/seguranca");
    await openSecurityRow(page, "Senha");
    await button(page, "Alterar senha").click();
    await page.getByLabel("Senha atual").fill(ana.password);
    await page.getByLabel("Nova senha").fill(password);
    await button(page, "Alterar senha").click();
    await expect(page.getByText("Senha alterada. As outras sessões foram encerradas.")).toBeVisible();
    expect((await call(other, "GET", "/me")).status).toBe(401);
    expect((await call(other, "POST", "/sessions/refresh")).status).toBe(401);
    expect((await call(other, "POST", "/sign-in", ana)).status).toBe(401);

    await link(page, "Ver atividade").click();
    await expect(heading(page, "Atividade de segurança")).toBeVisible();
    await expect(rows(page)).toHaveCount(already.length + 2);
    await expect(rows(page).first()).toContainText("Senha alterada");
    await expect(rows(page).first()).toContainText("Nesta sessão");
    expect((await events(context)).map(({ event, is_current_session }) => [event, is_current_session])).toEqual([
      ["password_changed", true],
      ["session_started", false],
      ...already.map(({ event, is_current_session }) => [event, is_current_session]),
    ]);
    expect(already.at(0)).toMatchObject({ event: "session_started", is_current_session: true });
    expect(linesOf(/^INSERT INTO auth\.person_events /, id)).toHaveLength(already.length + 2);
    expect(inAccounts(id)).toEqual(before);
  });

  test(`with ${who}, a session ended on another device drops the page, which comes back after signing in`, async ({
    page,
    context,
    newContext,
  }) => {
    const ana = await register(who, context);
    const ended = (await kinds(context)).filter((event) => event === "session_ended").length;
    await page.goto(activityPath);
    await expect(rows(page).first()).toContainText("Nesta sessão");
    const other = await (await openOnAnotherDevice(newContext, ana)).newPage();
    await other.goto("/configuracoes/seguranca");
    await openSecurityRow(other, "Aparelhos conectados");
    await button(other, /^Encerrar sessão: /).click();
    await expect(other.getByText("Sessão encerrada.")).toBeVisible();

    // The next page waits, to see that this one lets go of the content before it arrives. Meanwhile Playwright
    // answers no locator, so the page itself says when its title is gone.
    const { promise: emptied, resolve: empty } = Promise.withResolvers<string>();
    await page.exposeFunction("contentGone", empty);
    await page.evaluate(() => {
      new MutationObserver((_, observer) => {
        if (document.querySelector("h1")) return;
        observer.disconnect();
        (window as unknown as { contentGone: (left: string) => void }).contentGone(document.body.innerText);
      }).observe(document.body, { childList: true, subtree: true });
    });
    const { promise: arrival, resolve: arrive } = Promise.withResolvers<void>();
    await page.route(/\/entrar\?/, async (route) => {
      await arrival;
      await route.continue();
    });
    await page.evaluate(() => void window.dispatchEvent(new Event("focus")));
    expect(await emptied).not.toMatch(/Entrada no|Atividade/);
    expect(new URL(page.url()).pathname).toBe(activityPath);
    arrive();
    await expect(page).toHaveURL(`/entrar?aviso=sessao-encerrada&voltar=${encodeURIComponent(activityPath)}`);
    await expect(page.getByText("Sua sessão terminou. Entre de novo.")).toBeVisible();

    await signIn(page, ana);
    await expect(page).toHaveURL(activityPath);
    await expect(rows(page).filter({ hasText: "Sessão encerrada" })).toHaveCount(ended + 1);
  });
}

test("neither the owner nor an admin sees what happened to the login of an assistant", async ({
  page,
  context,
  newContext,
}) => {
  await signUpOwner(context, "Ana");
  const [davi, bia] = [await newContext(), await newContext()];
  await joinAccount(context, davi, "Davi", "admin");
  const person = await joinAccount(context, bia, "Bia", "assistant");
  const biaId = await idOf(bia);
  const before = inAccounts(biaId);
  const managers = [context, davi];
  const own = await Promise.all(managers.map((manager) => events(manager)));

  const other = await openOnAnotherDevice(newContext, person);
  const [{ occurred_at: since }] = await events(bia);
  await send(bia, "PUT", "/password", { current_password: person.password, password: "Outra-senha-longa-2!" });
  expect((await call(other, "GET", "/me")).status).toBe(401);
  await send(bia, "POST", "/two-factor", { current_password: "Outra-senha-longa-2!" });
  expect(await kinds(bia)).toEqual(["password_changed", "session_started", "session_started"]);

  // Something of the account, done later: once it is in the audit, what came before would be too.
  const guest = await send<{ id: string }>(context, "POST", "/invitations", {
    email: newPerson("Convidada").email,
    role: "assistant",
  });
  for (const [index, manager] of managers.entries()) {
    const later = async () =>
      (await auditRecords(manager)).filter(({ occurred_at }) => Date.parse(occurred_at) >= Date.parse(since));
    await expect.poll(async () => (await later()).map(({ entity_id }) => entity_id)).toContain(guest.id);
    expect((await later()).filter((record) => JSON.stringify(record).includes(biaId))).toEqual([]);
    for (const query of ["", `&user_id=${biaId}`]) expect(await events(manager, query)).toEqual(own[index]);
  }
  expect(inAccounts(biaId)).toEqual(before);

  await page.goto("/configuracoes/auditoria");
  await expect(page.getByText(/cada pessoa vê só as suas/)).toBeVisible();
  await expect(button(page, /^Ver alterações/).first()).toBeVisible();
  await expect(page.getByRole("main")).not.toContainText(/Senha alterada|Entrada no|password|session/);
  await link(page, "Ver a sua atividade").click();
  await expect(rows(page)).toHaveCount(own[0].length);
  await expect(rows(page).filter({ hasText: "Senha alterada" })).toHaveCount(0);
});

test("changed bank details have a text of their own and leave no value anywhere", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const id = await idOf(context);
  const before = inAccounts(id);
  const values = { bank: "Banco Inventado", account: "98765432101", pix: newCpf() };
  const save = (step: string, data: object) => send(context, "PUT", `/profile/${step}`, data);
  await save("bank-details", {
    version: 0,
    bank_name: values.bank,
    bank_branch: "0001",
    bank_account: values.account,
    bank_account_type: "checking",
    pix_key: { type: "cpf", value: values.pix },
  });
  await save("identification", { version: 0, professional_name: "Ana Corretora" });

  expect(await kinds(context)).toEqual(["profile_changed", "bank_details_changed", "session_started"]);
  for (const event of await events(context)) {
    expect(Object.keys(event).toSorted()).toEqual(["channel", "event", "id", "is_current_session", "occurred_at"]);
  }
  await page.goto(activityPath);
  await expect(rows(page)).toHaveCount(3);
  await expect(rows(page).nth(1)).toContainText("Dados bancários ou Pix alterados");
  const shown = await page.getByRole("main").innerText();
  const recorded = linesOf(/^INSERT INTO (auth\.person_events|kernel\.outbox|audit\.records) /, id).join("\n");
  expect(recorded).toContain("bank_details_changed");
  const logs = ["api", "web", "caddy", "postgres"].map(serviceLogs).join("\n");
  for (const value of Object.values(values)) {
    for (const [where, text] of Object.entries({ shown, recorded, logs })) expect(text.includes(value), `${value} ${where}`).toBe(false);
  }
  expect(inAccounts(id)).toEqual(before);
});

for (const who of ["no account", "several accounts and none active"] as const) {
  test(`with ${who}, only Segurança opens in Configurações`, async ({ page, context }) => {
    await register(who, context);
    const [url, title] = who === "no account" ? ["/criar-conta", "Falta só este passo"] : [undefined, "Escolha uma conta"];
    const asked = new Set<string>();
    page.on("request", (request) => {
      const { pathname } = new URL(request.url());
      if (pathname.startsWith("/api/")) asked.add(pathname);
    });
    const closed = readdirSync(settings, { withFileTypes: true })
      .filter((entry) => entry.isDirectory() && entry.name !== "seguranca")
      .map(({ name }) => `/configuracoes/${name}`);
    expect(closed.length).toBeGreaterThan(4);
    for (const path of ["/configuracoes", ...closed]) {
      await page.goto(path);
      await expect(page, path).toHaveURL(url ?? path);
      await expect(heading(page, title)).toBeVisible();
    }
    // Who left an agency reads there what waits for the new account.
    const waiting = who === "no account" && process.env.DEPARTURES_ENABLED === "true" ? ["/api/departures"] : [];
    // The title comes ready from the server, and the page only asks once its code runs.
    await expect
      .poll(() => [...asked].filter((path) => path !== "/api/opened-invitation"))
      .toEqual(["/api/me", ...waiting]);
    for (const [path, title] of [["/configuracoes/seguranca", "Segurança"], [activityPath, "Atividade de segurança"]]) {
      await page.goto(path);
      await expect(heading(page, title)).toBeVisible();
    }
  });
}
