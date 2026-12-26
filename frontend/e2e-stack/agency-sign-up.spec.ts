import type { Page } from "@playwright/test";
import { agencyApiUrl, newCnpj } from "./stack";
import { openSecurityRow } from "../e2e/security-rows";
import {
  button,
  confirmBothChannels,
  expect,
  fillSignUp,
  get,
  newPerson,
  signIn,
  test,
  type Person,
  type Schemas,
} from "./test";

/** From here on the screens talk to the API that offers agencies. It is closed to sign-ups, which stay where they are. */
const offerAgencies = (page: Page) =>
  page.route(/\/api\/(?!sign-ups)/, async (route) => {
    const { pathname, search } = new URL(route.request().url());
    await route.fulfill({ response: await route.fetch({ url: agencyApiUrl + pathname.replace(/^\/api/, "") + search }) });
  });

async function signUpOnScreen(page: Page, person: Person) {
  await offerAgencies(page);
  await page.goto("/cadastro");
  await fillSignUp(page, person);
  await confirmBothChannels(page, person);
  await expect(page).toHaveURL("/criar-conta");
  await expect(page.getByRole("radio", { name: /^Corretor individual/ })).not.toBeChecked();
  await expect(page.getByRole("radio", { name: /^Imobiliária/ })).not.toBeChecked();
}

async function signOutAndIn(page: Page, person: Person) {
  await page.goto("/configuracoes/seguranca");
  await openSecurityRow(page, "Aparelhos conectados");
  await button(page, "Sair").click();
  await expect(page).toHaveURL("/entrar");
  expect((await page.context().request.get("/api/me")).status()).toBe(401);
  await signIn(page, person);
  await expect(page).toHaveURL("/");
}

const accounts = async (page: Page) => (await get<Schemas["CurrentUserDto"]>(page.context(), "/me")).workspaces ?? [];

test("with agencies offered, a broker chooses the kind, opens an individual account and signs in again", async ({ page }) => {
  const ana = newPerson("Ana");
  await signUpOnScreen(page, ana);

  await button(page, "Criar conta").click();
  await expect(page.getByText("Escolha o tipo da conta.")).toBeVisible();
  expect(await accounts(page)).toEqual([]);

  await page.getByRole("radio", { name: /^Corretor individual/ }).check();
  await expect(page.getByLabel("Nome da conta")).toHaveValue(ana.name);
  await page.getByLabel("CPF", { exact: true }).fill(ana.cpf);
  await button(page, "Criar conta").click();
  await expect(page).toHaveURL("/");
  await expect(page.getByText("Conta criada.")).toBeVisible();

  await signOutAndIn(page, ana);
  expect(await accounts(page)).toMatchObject([{ name: ana.name, kind: "individual", role: "owner" }]);
});

test("with agencies offered, an agency is opened by its CNPJ and its owner signs in again", async ({ page }) => {
  const bia = newPerson("Bia");
  await signUpOnScreen(page, bia);

  await page.getByRole("radio", { name: /^Imobiliária/ }).check();
  await expect(page.getByLabel("CPF", { exact: true })).toHaveCount(0);
  await page.getByLabel("Nome da conta").fill(bia.account);
  await page.getByLabel("CNPJ", { exact: true }).fill(newCnpj());
  await button(page, "Criar conta").click();
  await expect(page).toHaveURL("/");
  await expect(page.getByText("Conta criada.")).toBeVisible();

  await signOutAndIn(page, bia);
  expect(await accounts(page)).toMatchObject([{ name: bia.account, kind: "agency", role: "owner" }]);
});
