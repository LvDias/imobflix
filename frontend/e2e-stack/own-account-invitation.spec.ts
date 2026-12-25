import type { BrowserContext } from "@playwright/test";
import { agencyApiUrl, emailLink, webUrl } from "./stack";
import {
  button,
  call,
  confirmBothChannels,
  expect,
  fillSignUp,
  get,
  heading,
  newPerson,
  newPhone,
  region,
  send,
  signIn,
  signUpOwner,
  test,
  type Schemas,
} from "./test";

test.describe.configure({ timeout: 180_000 });

type Contact = Schemas["ContactDto"];
type Invitation = Schemas["InvitationDto"];

const title = "Convite para criar a sua conta";
const linkTo = (email: string) => emailLink(email, "Convite para criar sua conta no Imobflix");
const me = (of: BrowserContext) => get<Schemas["CurrentUserDto"]>(of, "/me");
const members = async (of: BrowserContext) => (await get<Schemas["MemberDto"][]>(of, "/members")).map(({ name }) => name);
const customers = async (of: BrowserContext) => (await get<Contact[]>(of, "/contacts?per_page=100")).map(({ name }) => name);
const register = (by: BrowserContext, name: string) =>
  send<Contact>(by, "POST", "/contacts", { name, whatsapp: newPhone() });

/**
 * The site with the sign-up closed, only for this browser: the API with SIGN_UP_OPEN=false, over the same database,
 * answers the sign-up of its pages. The rest stays with the API of the web, because that one also has agencies on.
 */
const closeSignUp = (context: BrowserContext) =>
  context.route(`${webUrl}/api/sign-ups**`, async (route) => {
    const response = await route.fetch({ url: route.request().url().replace(`${webUrl}/api`, agencyApiUrl) });
    await route.fulfill({ response });
  });

test("closed, who is invited only to create an account ends in their own, apart from who invited", async ({
  page,
  context,
  newContext,
}) => {
  const ana = await signUpOwner(context, "Ana");
  const customerOfAna = await register(context, "Rui Inventado");
  const bia = newPerson("Bia");

  await test.step("the owner invites on the screen", async () => {
    await page.goto("/configuracoes/membros");
    await button(page, "Convidar pessoa").first().click();
    const invite = page.getByRole("dialog", { name: "Convidar pessoa" });
    await invite.getByLabel("E-mail").fill(bia.email);
    await invite.getByRole("radio", { name: /^Criar a própria conta/ }).check();
    await invite.getByRole("button", { name: "Enviar convite" }).click();
    await expect(page.getByText(`Convite enviado para ${bia.email}. Avise a pessoa: o e-mail não diz quem convidou.`)).toBeVisible();
    await expect(page.getByText("Para criar conta", { exact: true }).filter({ visible: true })).toBeVisible();
  });
  const link = await linkTo(bia.email);

  const biaContext = await newContext();
  await closeSignUp(biaContext);
  const biaPage = await biaContext.newPage();

  await test.step("without the link, the sign-up is closed", async () => {
    await biaPage.goto("/cadastro");
    await expect(heading(biaPage, "O cadastro está fechado no momento")).toBeVisible();
    await expect(biaPage.getByLabel("Nome completo")).toHaveCount(0);
  });

  await test.step("the link opens it, and does not tell who invited", async () => {
    await biaPage.goto(link);
    await expect(heading(biaPage, title)).toBeVisible();
    expect(biaPage.url()).not.toContain("token");
    for (const secret of [ana.name, ana.account, ana.email]) {
      await expect(biaPage.locator("body")).not.toContainText(secret);
    }
    await biaPage.getByRole("link", { name: "Fazer cadastro" }).click();
    await expect(biaPage.getByText("Use o e-mail que recebeu o convite.")).toBeVisible();
  });

  await test.step("she signs up with both codes and creates her account", async () => {
    await fillSignUp(biaPage, bia);
    await confirmBothChannels(biaPage, bia);
    await expect(biaPage).toHaveURL("/criar-conta?convite=conta");
    // Forgotten: nothing of it is left in this browser to join an account with.
    expect((await call(biaContext, "GET", "/opened-invitation")).status).toBe(404);
    expect(await me(biaContext)).toMatchObject({ workspace: null });
    await biaPage.getByLabel("CPF", { exact: true }).fill(bia.cpf);
    await button(biaPage, "Criar conta").click();
    await expect(biaPage).toHaveURL("/");
    await expect(region(biaPage, "Comece pelo primeiro cliente")).toBeVisible();
  });

  await test.step("neither account sees anything of the other", async () => {
    const [hers, inviting] = [await me(biaContext), await me(context)];
    expect(hers.workspace).toMatchObject({ role: "owner" });
    expect(hers.workspace?.id).not.toBe(inviting.workspace?.id);
    expect(hers.workspaces).toHaveLength(1);
    expect(inviting.workspaces).toHaveLength(1);

    expect(await customers(biaContext)).toEqual([]);
    expect((await call(biaContext, "GET", `/contacts/${customerOfAna.id}`)).status).toBe(404);
    const customerOfBia = await register(biaContext, "Olga Inventada");
    expect(await customers(context)).toEqual([customerOfAna.name]);
    expect((await call(context, "GET", `/contacts/${customerOfBia.id}`)).status).toBe(404);

    expect(await members(biaContext)).toEqual([bia.name]);
    expect(await members(context)).toEqual([ana.name]);
    expect(await get(biaContext, "/invitations")).toEqual([]);
  });

  await test.step("who invited is not told that she signed up", async () => {
    const [invitation, ...others] = await get<Invitation[]>(context, "/invitations");
    expect(others).toEqual([]);
    expect(invitation).toMatchObject({ email: bia.email, kind: "own_account", is_expired: false });
    await page.reload();
    await expect(page.getByText(bia.email).filter({ visible: true })).toBeVisible();
    await expect(page.getByText(bia.name)).toHaveCount(0);
  });
});

test("who already has an account and opens the link does not get a second one", async ({ context, newContext }) => {
  const ana = await signUpOwner(context, "Ana");
  const caio = await signUpOwner(await newContext(), "Caio");
  await send(context, "POST", "/invitations", { email: caio.email, kind: "own_account" });

  const browser = await newContext();
  await closeSignUp(browser);
  const page = await browser.newPage();
  await page.goto(await linkTo(caio.email));
  await expect(heading(page, title)).toBeVisible();
  await page.getByRole("link", { name: "Entrar", exact: true }).click();
  await expect(page).toHaveURL(/\/entrar\?/);
  await signIn(page, caio);

  await expect(page).toHaveURL("/convite");
  await expect(page.getByText("Você já tem a sua conta no Imobflix. Não precisa fazer mais nada.")).toBeVisible();
  for (const name of [/^Criar/, "Aceitar convite"]) await expect(button(page, name)).toHaveCount(0);
  const before = await me(browser);
  expect(before.workspaces).toHaveLength(1);

  await test.step("nor by the API, which neither joins nor creates", async () => {
    const { id: invitation_id } = await get<Schemas["OpenedInvitationDto"]>(browser, "/opened-invitation");
    expect((await call(browser, "POST", "/opened-invitation/accept", { invitation_id })).status).toBe(404);
    const second = { name: "Outra conta", document_type: "cpf", document: newPerson("Davi").cpf };
    expect((await call(browser, "POST", "/workspaces", second)).status).toBe(409);
  });

  await button(page, "Ir para o Início").click();
  await expect(page).toHaveURL("/");
  await expect(heading(page, "Início")).toBeVisible();
  expect((await call(browser, "GET", "/opened-invitation")).status).toBe(404);
  expect((await me(browser)).workspaces).toEqual(before.workspaces);
  expect(await members(context)).toEqual([ana.name]);
});
