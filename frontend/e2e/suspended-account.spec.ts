import type { BrowserContext, Page } from "@playwright/test";
import { expectAccessible } from "./axe";
import { expectInReach, expectNothingLost, largeText } from "./large-text";
import { expect, owner, test } from "./test";

const mine = { ...owner.workspaces![0]!, name: "Imobiliária Exemplo de Nome Muito Comprido Para Caber na Tela", kind: "agency" as const };
const other = { id: "0193e0a0-0000-7000-8000-0000000000b2", name: "Conta Dois", kind: "individual" as const, role: "owner" as const, is_suspended: false };
const customer = { id: "0193e0a0-0000-7000-8000-0000000000c1", version: 1, contact_type: "person", name: "Cliente Exemplo", whatsapp: "+5562999990000", profiles: [], labels: [], first_contact_on: "2026-12-01", legal_basis: "pre_contract" };
const refusal = { status: 403, json: { error: { code: "account_suspended", field: null, message: "Esta conta está suspensa. Fale com o suporte." } } };
// What belongs to the person, which a suspended account does not close.
const ofPerson = /^(me($|\/)|sessions|two-factor|active-workspace$|sign-out$)/;

async function serve(context: BrowserContext, start: { suspended: boolean }) {
  const session = { suspended: start.suspended, active: mine.id, asked: [] as string[] };
  await context.route("**/api/**", async (route) => {
    const path = new URL(route.request().url()).pathname.replace("/api/", "");
    if (path === "me") {
      const workspaces = [{ ...mine, is_suspended: session.suspended }, other];
      return route.fulfill({ json: { data: { ...owner, workspaces, workspace: { ...owner.workspace!, id: session.active } } } });
    }
    if (path === "active-workspace") {
      session.active = route.request().postDataJSON().workspace_id;
      return route.fulfill({ json: { data: { ...owner.workspace!, id: session.active } } });
    }
    if (ofPerson.test(path)) return route.fallback();
    session.asked.push(path);
    if (session.suspended && session.active === mine.id) return route.fulfill(refusal);
    if (path === "contacts") return route.fulfill({ json: { data: [customer], meta: { page: 1, per_page: 20, total: 1 } } });
    return route.fallback();
  });
  return session;
}

const heading = (page: Page) => page.getByRole("heading", { level: 1, name: "Conta suspensa" });

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`a suspended account opens only its own page at ${width}px ${colorScheme}`, async ({ page, context }) => {
      const session = await serve(context, { suspended: true });
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      for (const path of ["/", "/clientes", "/financeiro", "/configuracoes"]) {
        await page.goto(path);
        await expect(heading(page)).toBeVisible();
        await expect(page).toHaveURL(path);
        await expect(page.getByRole("navigation")).toHaveCount(0);
      }
      await expect(page.getByText(mine.name)).toBeVisible();
      await expectAccessible(page, width);
      expect(session.asked).toEqual([]);
      await page.getByRole("button", { name: /^Conta Dois/ }).click();
      await expect(page.getByRole("navigation", { name: "Principal" }).filter({ visible: true })).toBeVisible();
      await expect(heading(page)).toHaveCount(0);
    });
  }
}

test("a suspended account at 320 px with large text", async ({ page, context }) => {
  await largeText(page);
  await serve(context, { suspended: true });
  await page.goto("/");
  await expect(heading(page)).toBeVisible();
  await expectNothingLost(page);
  await expectInReach(page.getByRole("button", { name: /^Conta Dois/ }));
  await expectInReach(page.getByRole("link", { name: "Segurança do seu acesso" }));
  await expectInReach(page.getByRole("button", { name: "Sair" }));
});

test("who only takes part in a suspended account reaches the form of their own, at 320 px with large text", async ({ page, context }) => {
  const workspaces = [{ ...mine, role: "broker" as const, is_suspended: true }];
  await context.route("**/api/me", (route) =>
    route.fulfill({ json: { data: { ...owner, workspaces, workspace: { ...owner.workspace!, id: mine.id, role: "broker" } } } }),
  );
  await largeText(page);
  await page.goto("/");
  await expect(heading(page)).toBeVisible();
  await expectNothingLost(page);
  await expectInReach(page.getByRole("link", { name: "Criar conta individual" }));
  await page.getByRole("link", { name: "Criar conta individual" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Criar conta individual" })).toBeVisible();
  await expect(page.getByRole("textbox", { name: "CPF" })).toBeEnabled();
  await expect(page).toHaveURL("/criar-conta?tipo=individual");
});

test("suspended with text being typed: nothing of the account stays, not even in the page left behind", async ({ page, context }) => {
  const session = await serve(context, { suspended: false });
  await page.goto("/clientes");
  await expect(page.getByText(customer.name).filter({ visible: true }).first()).toBeVisible();
  await page.getByRole("link", { name: "Agenda", exact: true }).filter({ visible: true }).click();
  await expect(page).toHaveURL(/agenda/);
  await page.goBack();
  await page.getByRole("button", { name: "Novo cliente" }).click();
  const sheet = page.getByRole("dialog", { name: "Novo cliente" });
  await sheet.getByLabel("Nome").fill("Texto digitado");
  await sheet.getByLabel("WhatsApp").fill("62999990000");
  await sheet.getByRole("radio", { name: "Eu trouxe" }).click();
  session.suspended = true;
  await sheet.getByRole("button", { name: "Salvar", exact: true }).click();

  await expect(heading(page)).toBeVisible();
  await expect(page).toHaveURL("/clientes");
  await expect(page.getByText("O que você digitou não foi salvo.")).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  const text = await page.evaluate(() => document.documentElement.textContent);
  expect(text).not.toContain(customer.name);
  expect(text).not.toContain("Texto digitado");
  session.asked.length = 0;

  session.suspended = false;
  await page.reload();
  await expect(page.getByText(customer.name).filter({ visible: true }).first()).toBeVisible();
});

test("suspended while another tab opens a second account: the first tab keeps nothing of it", async ({ page, context }) => {
  const session = await serve(context, { suspended: false });
  await page.goto("/clientes");
  await expect(page.getByText(customer.name).filter({ visible: true }).first()).toBeVisible();
  await page.getByRole("button", { name: "Novo cliente" }).click();
  await page.getByRole("dialog", { name: "Novo cliente" }).getByLabel("Nome").fill("Texto digitado");
  session.suspended = true;
  const second = await context.newPage();
  await second.goto("/");
  await second.getByRole("button", { name: /^Conta Dois/ }).click();
  await expect(second.getByRole("navigation", { name: "Principal" }).filter({ visible: true })).toBeVisible();

  await page.bringToFront();
  await expect(page.getByText(`A conta ${mine.name} está suspensa. O que você digitou não foi salvo.`)).toBeVisible();
  await expect(page).toHaveURL("/");
  await expect(page.locator("[data-account-changed]")).toHaveCount(0);
  const text = await page.evaluate(() => document.documentElement.textContent);
  expect(text).not.toContain(customer.name);
  expect(text).not.toContain("Texto digitado");
});
