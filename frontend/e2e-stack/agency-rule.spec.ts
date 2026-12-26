import type { BrowserContext, Page } from "@playwright/test";
import { emailLink } from "./stack";
import {
  auditRecords,
  button,
  call,
  expect,
  get,
  heading,
  joinAccount,
  newPerson,
  region,
  send,
  signUp,
  signUpAgency,
  signUpOwner,
  test,
  type Person,
  type Schemas,
} from "./test";

type Rule = Schemas["AgencyRuleDto"];
type Failure = Schemas["ErrorBody"];

const members = "/configuracoes/membros";
const changed = "A regra mudou. Leia de novo antes de aceitar.";

const ruleOf = (context: BrowserContext) => get<Rule>(context, "/agency-rule");
const setDeadline = (owner: BrowserContext, hold_days: number) => send(owner, "PUT", "/agency-rule", { hold_days });
const acceptances = async (context: BrowserContext) =>
  (await get<Schemas["AcceptedRuleDto"][]>(context, "/me/rule-acceptances?per_page=100")).map(
    ({ workspace_name, text_version, hold_days }) => [workspace_name, text_version, hold_days],
  );
const team = async (context: BrowserContext) =>
  (await get<Schemas["MemberDto"][]>(context, "/members?per_page=100")).map(({ name }) => name);
const auditOf = async (owner: BrowserContext, entity: string, action: string) =>
  (await auditRecords(owner)).filter((record) => record.entity === entity && record.action === action).map(({ changes }) => changes);

const box = (page: Page) => page.getByRole("checkbox", { name: /^Li e aceito esta regra\./ });
const deadlineIn = (scope: Page | ReturnType<Page["getByRole"]>, days: string) =>
  scope.getByRole("heading", { name: `Negócios retidos: até ${days}`, exact: true });
const section = (page: Page) => region(page, "Regra da imobiliária");
// Up to date, it is one closed line.
const openSection = (page: Page) => section(page).getByRole("button", { name: /^Regra da imobiliária Prazo de/ }).click();
const comeBack = (page: Page) =>
  page.evaluate(() => void document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));

/** Someone with a finished sign-up, looking at the invitation that arrived by e-mail. */
async function openInvitation(owner: BrowserContext, context: BrowserContext, name: string, role: Schemas["InvitationDto"]["role"] = "broker") {
  const person: Person = newPerson(name);
  await signUp(context, person);
  await send(owner, "POST", "/invitations", { email: person.email, role });
  const page = await context.newPage();
  const link = await emailLink(person.email, "Você recebeu um convite no Imobflix");
  await page.goto(link);
  await expect(button(page, "Aceitar convite")).toBeVisible();
  return { person, page, link };
}

test("nobody joins an agency without ticking the rule, and what was accepted is kept", async ({ context, newContext }) => {
  const ana = await signUpAgency(context, "Ana");
  const bruno = await newContext();
  const { person, page } = await openInvitation(context, bruno, "Bruno");
  await expect(heading(page, `Convite para ${ana.account}`)).toBeVisible();
  await expect(deadlineIn(page, "90 dias")).toBeVisible();
  await expect(box(page)).not.toBeChecked();

  await button(page, "Aceitar convite").click();
  await expect(box(page)).toBeFocused();
  await expect(page.getByText("Marque a caixa para aceitar o convite.")).toBeVisible();
  const right = { accepted: true, text_version: 1, hold_days: 90 };
  const { id: invitation_id } = await get<Schemas["OpenedInvitationDto"]>(bruno, "/opened-invitation");
  for (const [field, body] of [
    [null, undefined],
    [null, { rule: right }],
    ["accepted", { invitation_id }],
    ["accepted", { invitation_id, rule: { ...right, accepted: false } }],
    ["text_version", { invitation_id, rule: { ...right, text_version: 2 } }],
    ["hold_days", { invitation_id, rule: { ...right, hold_days: 30 } }],
  ] as const) {
    const refused = await call<Failure>(bruno, "POST", "/opened-invitation/accept", body);
    expect([refused.status, refused.body.error.field], JSON.stringify(body)).toEqual([422, field]);
  }
  expect(await team(context)).toEqual([ana.name]);
  expect(await get(bruno, "/me")).toMatchObject({ workspace: null });
  expect(await acceptances(bruno)).toEqual([]);

  const davi = await newContext();
  const asAdmin = (await openInvitation(context, davi, "Davi", "admin")).page;
  await button(asAdmin, "Aceitar convite").click();
  await expect(asAdmin.getByText("Marque a caixa para aceitar o convite.")).toBeVisible();
  expect((await call(davi, "POST", "/opened-invitation/accept")).status).toBe(422);
  expect(await get(davi, "/me")).toMatchObject({ workspace: null });

  const before = Date.now();
  await box(page).check();
  await button(page, "Aceitar convite").click();
  await expect(page.getByText(`Agora você participa da conta ${ana.account}.`)).toBeVisible();
  expect((await team(context)).toSorted()).toEqual([ana.name, person.name].toSorted());
  const { current, accepted } = await ruleOf(bruno);
  expect(current).toEqual({ text_version: 1, hold_days: 90 });
  expect(accepted).toMatchObject({ text_version: 1, hold_days: 90 });
  // The clock of the containers may differ from this one by a little.
  expect(Math.abs(Date.parse(accepted!.accepted_at) - before)).toBeLessThan(30_000);
  expect(await acceptances(bruno)).toEqual([[ana.account, 1, 90]]);
  await expect
    .poll(() => auditOf(context, "member", "created"))
    .toEqual([expect.objectContaining({ role: "broker", hold_days: 90, rule_text_version: 1 })]);
});

test("a deadline changed with the invitation open is shown, unticked, and accepted with the new number", async ({
  page: owner,
  context,
  newContext,
}) => {
  await signUpAgency(context, "Ana");
  const bruno = await newContext();
  const { page } = await openInvitation(context, bruno, "Bruno");
  const answers: number[] = [];
  page.on("response", (response) => {
    if (response.url().endsWith("/api/opened-invitation/accept")) answers.push(response.status());
  });

  await test.step("the owner changes it on the screen", async () => {
    await box(page).check();
    await owner.goto(members);
    await openSection(owner);
    await button(owner, "Alterar prazo").click();
    const sheet = owner.getByRole("dialog", { name: "Alterar prazo" });
    const days = sheet.getByLabel("Prazo dos negócios retidos, em dias");
    await expect(days).toHaveValue("90");
    await days.fill("181");
    await sheet.getByRole("button", { name: "Salvar" }).click();
    await expect(sheet.getByText("Informe um número inteiro de 1 a 180.")).toBeVisible();
    await days.fill("30");
    await expect(sheet.getByText(/inclusive com convite já enviado/)).toBeVisible();
    await sheet.getByRole("button", { name: "Salvar" }).click();
    await expect(owner.getByText("Prazo alterado para 30 dias.")).toBeVisible();
    await expect(section(owner)).toContainText("Prazo dos negócios retidos: 30 dias");
  });

  await test.step("the old tick is refused by the server and does not hold for the new number", async () => {
    await expect(deadlineIn(page, "90 dias")).toBeVisible();
    await button(page, "Aceitar convite").click();
    await expect(page.getByText(changed)).toBeVisible();
    await expect(deadlineIn(page, "30 dias")).toBeVisible();
    await expect(box(page)).not.toBeChecked();
    expect(answers).toEqual([422]);
    await button(page, "Aceitar convite").click();
    await expect(page.getByText("Marque a caixa para aceitar o convite.")).toBeVisible();
    expect(answers).toEqual([422]);
  });

  await box(page).check();
  await button(page, "Aceitar convite").click();
  await expect(page.getByText(/^Agora você participa da conta /)).toBeVisible();
  expect(answers).toEqual([422, 200]);
  expect((await ruleOf(bruno)).accepted).toMatchObject({ text_version: 1, hold_days: 30 });
  expect((await acceptances(bruno)).map(([, , days]) => days)).toEqual([30]);
  await expect
    .poll(async () => (await auditOf(context, "workspace", "updated")).map((changes) => (changes as { hold_days: unknown }).hold_days))
    .toEqual([[90, 30]]);
});

test("who is already in keeps the deadline they accepted until they accept the new one", async ({ context, newContext }) => {
  const ana = await signUpAgency(context, "Ana");
  const bruno = await newContext();
  await joinAccount(context, bruno, "Bruno", "broker");
  await setDeadline(context, 30);
  const page = await bruno.newPage();
  await page.goto(members);
  const accept = section(page).getByRole("button", { name: "Ler e aceitar" });
  const sheet = page.getByRole("dialog", { name: "Regra da imobiliária" });
  const numbers = sheet.getByRole("definition");
  const inForce = async () => (await ruleOf(bruno)).accepted?.hold_days;

  await test.step("both numbers are there, and nothing is blocked", async () => {
    await expect(section(page)).toContainText("Você aceitou 90 dias. O prazo atual é de 30 dias.");
    await expect(section(page)).toContainText("Enquanto você não aceitar o novo, vale o que você aceitou.");
    await send(bruno, "POST", "/contacts", { name: "Cliente Inventado", whatsapp: "11912345678", ownership: "me" });
    await accept.click();
    await expect(numbers).toHaveText([/^90\sdias, em /, "30 dias"]);
    await expect(deadlineIn(sheet, "30 dias")).toBeVisible();
    await sheet.getByRole("button", { name: "Aceitar regra" }).click();
    await expect(sheet.getByText("Marque a caixa para aceitar a regra.")).toBeVisible();
    await sheet.getByRole("button", { name: "Agora não" }).click();
    await expect(sheet).toHaveCount(0);
    expect(await inForce()).toBe(90);
  });

  await test.step("a change while the sheet is open is shown before it is accepted", async () => {
    await accept.click();
    await box(page).check();
    await setDeadline(context, 60);
    await sheet.getByRole("button", { name: "Aceitar regra" }).click();
    await expect(sheet.getByText(changed)).toBeVisible();
    await expect(deadlineIn(sheet, "60 dias")).toBeVisible();
    await expect(numbers).toHaveText([/^90\sdias, em /, "60 dias"]);
    await expect(box(page)).not.toBeChecked();
    expect(await inForce()).toBe(90);
  });

  await test.step("a tick given before leaving the window does not hold for what changed meanwhile", async () => {
    await sheet.getByRole("button", { name: "Agora não" }).click();
    await accept.click();
    await expect(box(page)).not.toBeChecked();
    await expect(sheet.getByText(changed)).toHaveCount(0);
    await box(page).check();
    await setDeadline(context, 1);
    await comeBack(page);
    await expect(numbers).toHaveText([/^90\sdias, em /, "1 dia"]);
    await expect(sheet.getByText(changed)).toBeVisible();
    await expect(box(page)).not.toBeChecked();
    await sheet.getByRole("button", { name: "Aceitar regra" }).click();
    await expect(sheet.getByText("Marque a caixa para aceitar a regra.")).toBeVisible();
    expect(await inForce()).toBe(90);
  });

  await box(page).check();
  await sheet.getByRole("button", { name: "Aceitar regra" }).click();
  await expect(page.getByText("Você aceitou a nova regra, com prazo de 1 dia.")).toBeVisible();
  await expect(sheet).toHaveCount(0);
  await expect(section(page)).toContainText(/Você aceitou em .+, com prazo de 1\sdia para os\snegócios retidos\./);
  expect(await inForce()).toBe(1);
  expect(await acceptances(bruno)).toEqual([[ana.account, 1, 1], [ana.account, 1, 90]]);
  await expect
    .poll(() => auditOf(context, "member", "updated"))
    .toEqual([{ hold_days: [90, 1], rule_text_version: [1, 1] }]);
});

test("only the owner changes the deadline, and only who is not the owner accepts it", async ({ context, newContext }) => {
  await signUpAgency(context, "Ana");
  const answer = { accepted: true, text_version: 1, hold_days: 90 };
  for (const [name, role] of [["Davi", "admin"], ["Bruno", "broker"]] as const) {
    const member = await newContext();
    await joinAccount(context, member, name, role);
    expect((await call(member, "PUT", "/agency-rule", { hold_days: 1 })).status, role).toBe(403);
    expect((await ruleOf(member)).accepted, role).toMatchObject({ text_version: 1, hold_days: 90 });
    const page = await member.newPage();
    await page.goto(members);
    await openSection(page);
    await expect(section(page).getByText(/^Você aceitou em /)).toBeVisible();
    await expect(button(page, "Ler a regra")).toBeVisible();
    await expect(button(page, /(Alterar|Definir) prazo/)).toHaveCount(0);
  }
  expect((await call(context, "POST", "/agency-rule/acceptances", answer)).status).toBe(403);
  for (const hold_days of [0, 181, -1]) {
    const refused = await call<Failure>(context, "PUT", "/agency-rule", { hold_days });
    expect([refused.status, refused.body.error.field], String(hold_days)).toEqual([422, "hold_days"]);
  }
  expect(await ruleOf(context)).toEqual({ current: { text_version: 1, hold_days: 90 }, accepted: null });
  expect(await auditOf(context, "workspace", "updated")).toEqual([]);

  const stranger = await newContext();
  await signUpAgency(stranger, "Carla");
  await setDeadline(stranger, 7);
  expect((await ruleOf(context)).current?.hold_days).toBe(90);
});

test("each person reads every rule they accepted, and nobody else's, not even the owner", async ({ page: owner, context, newContext }) => {
  const ana = await signUpAgency(context, "Ana");
  const [bruno, davi] = [await newContext(), await newContext()];
  await joinAccount(context, bruno, "Bruno", "broker");
  await setDeadline(context, 30);
  await send(bruno, "POST", "/agency-rule/acceptances", { accepted: true, text_version: 1, hold_days: 30 });
  await joinAccount(context, davi, "Davi", "admin");

  const page = await bruno.newPage();
  await page.goto("/configuracoes/seguranca");
  await page.getByRole("link", { name: "Ver regras" }).click();
  await expect(heading(page, "Regras que aceitei")).toBeVisible();
  const rules = region(page, "Regras").getByRole("listitem");
  await expect(rules).toHaveCount(2);
  for (const [index, days] of ["30 dias", "90 dias"].entries()) {
    await expect(rules.nth(index)).toContainText(ana.account);
    await expect(rules.nth(index)).toContainText(`Prazo de ${days} · Versão 1`);
    await rules.nth(index).getByRole("button", { name: /^Ler a regra de / }).click();
    const sheet = page.getByRole("dialog", { name: `Regra aceita em ${ana.account}` });
    await expect(deadlineIn(sheet, days)).toBeVisible();
    await expect(sheet.getByRole("checkbox")).toHaveCount(0);
    await sheet.getByRole("button", { name: "Fechar", exact: true }).last().click();
    await expect(sheet).toHaveCount(0);
  }

  expect(await acceptances(davi)).toEqual([[ana.account, 1, 30]]);
  expect(await acceptances(context)).toEqual([]);
  // The card stays out until its list arrives: without waiting, its absence would prove nothing.
  const listed = owner.waitForResponse((response) => response.url().includes("/api/me/rule-acceptances"));
  await owner.goto("/configuracoes/seguranca");
  expect((await listed).status()).toBe(200);
  await expect(owner.getByRole("link", { name: "Ver atividade" })).toBeVisible();
  await expect(owner.getByRole("link", { name: "Ver regras" })).toHaveCount(0);
});

test("a tab left behind by another invitation accepts neither, and then the one it shows", async ({ context, newContext }) => {
  const ana = await signUpAgency(context, "Ana");
  const carla = await newContext();
  const outra = await signUpAgency(carla, "Carla");
  await setDeadline(carla, 30);
  const bruno = await newContext();
  const { person, page } = await openInvitation(context, bruno, "Bruno");
  await box(page).check();

  await send(carla, "POST", "/invitations", { email: person.email, role: "broker" });
  const other = await bruno.newPage();
  await other.goto(await emailLink(person.email, "Você recebeu um convite no Imobflix"));
  await expect(heading(other, `Convite para ${outra.account}`)).toBeVisible();

  await button(page, "Aceitar convite").click();
  await expect(page.getByText(/^Nada foi aceito\./)).toContainText(outra.account);
  await expect(heading(page, `Convite para ${outra.account}`)).toBeVisible();
  await expect(deadlineIn(page, "30 dias")).toBeVisible();
  await expect(box(page)).not.toBeChecked();
  expect(await get(bruno, "/me")).toMatchObject({ workspace: null });

  await box(page).check();
  await button(page, "Aceitar convite").click();
  await expect(page.getByText(`Agora você participa da conta ${outra.account}.`)).toBeVisible();
  expect(await acceptances(bruno)).toEqual([[outra.account, 1, 30]]);
  expect(await team(context)).toEqual([ana.name]);
});

test("the invitation of an individual account has no rule and joins as before", async ({ page: owner, context, newContext }) => {
  const ana = await signUpOwner(context, "Ana");
  const bruno = await newContext();
  const { page, link } = await openInvitation(context, bruno, "Bruno");
  expect(await get(bruno, "/opened-invitation")).not.toHaveProperty("rule");
  await expect(page.getByText(/^Quem tem acesso a clientes nesta conta vê todos eles/)).toBeVisible();
  await expect(page.getByRole("checkbox")).toHaveCount(0);
  await expect(page.getByText(/regra|retidos/i)).toHaveCount(0);
  const sent = page.waitForRequest("**/api/opened-invitation/accept");
  const { id: invitation_id } = await get<Schemas["OpenedInvitationDto"]>(bruno, "/opened-invitation");
  await button(page, "Aceitar convite").click();
  // Playwright does not give the body of this request: its length says that nothing else went along.
  expect((await (await sent).allHeaders())["content-length"]).toBe(String(JSON.stringify({ invitation_id }).length));
  await expect(page.getByText(`Agora você participa da conta ${ana.account}.`)).toBeVisible();
  for (const again of ["/convite", link]) {
    await page.goto(again);
    await expect(heading(page, "Você já aceitou este convite")).toBeVisible();
    await page.goto("/");
  }

  expect(await acceptances(bruno)).toEqual([]);
  for (const member of [context, bruno]) {
    expect((await call(member, "GET", "/agency-rule")).status).toBe(403);
    expect((await call(member, "PUT", "/agency-rule", { hold_days: 30 })).status).toBe(403);
    const answer = { accepted: true, text_version: 1, hold_days: 90 };
    expect((await call(member, "POST", "/agency-rule/acceptances", answer)).status).toBe(403);
  }
  await owner.goto(members);
  await expect(owner.getByText(ana.name).filter({ visible: true }).first()).toBeVisible();
  await expect(section(owner)).toHaveCount(0);
});
