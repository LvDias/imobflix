import { randomUUID } from "node:crypto";
import type { BrowserContext, Page } from "@playwright/test";
import { changeSuspension, resetLimits, webUrl } from "./stack";
import { button, call, expect, get, heading, joinAccount, newPhone, send, signUpOwner, test, type Schemas } from "./test";

const site = "https://corretora.example";
const customersOf = async (context: BrowserContext) =>
  (await get<Schemas["ContactSummaryDto"][]>(context, "/contacts?per_page=100")).map(({ name }) => name).sort();
const register = (context: BrowserContext, name: string) =>
  send<Schemas["ContactDto"]>(context, "POST", "/contacts", { name, whatsapp: newPhone() });
/** The text of the page, also what is hidden, and what the fields hold, which is not text. */
const everything = (page: Page) =>
  page.evaluate(() => {
    const fields = [...document.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>("input, textarea")];
    return [document.documentElement.textContent, ...fields.map(({ value }) => value)].join("\n");
  });

test("a suspended account closes at once, with its site form, and comes back as it was", async ({ page, context, newContext, request }) => {
  test.setTimeout(180_000);
  const ofRui = await newContext();
  const rui = await signUpOwner(ofRui, "Rui");
  const ana = await joinAccount(ofRui, context, "Ana", "assistant");
  await send(context, "POST", "/workspaces", { name: ana.account, document_type: "cpf", document: ana.cpf });
  const { workspaces } = await get<Schemas["CurrentUserDto"]>(context, "/me");
  const own = workspaces!.find(({ name }) => name === ana.account)!;
  const open = () => send(context, "PUT", "/active-workspace", { workspace_id: own.id });
  await open();

  const olga = await register(context, "Olga Inventada");
  await register(ofRui, "Davi Inventado");
  const form = await send<Schemas["LeadFormDto"]>(context, "POST", "/lead-forms", {
    name: "Contato do site",
    intent: "buy",
    sites: [site],
    consent_text: "Autorizo a Corretora Exemplo a falar comigo sobre imóveis.",
  });
  /** Someone fills in the form of the site. Again if another test, which sends from this address too, used up its limit. */
  const visit = async (name: string, status: number) => {
    const data = {
      submission_id: randomUUID(),
      name,
      whatsapp: newPhone(),
      consent: true,
      consent_version: form.consent_version,
      page_url: `${site}/contato`,
    };
    await expect(async () => {
      resetLimits();
      const response = await request.post(`${webUrl}/api/public/lead-forms/${form.key}/leads`, { headers: { Origin: site }, data });
      expect(response.status()).toBe(status);
    }).toPass({ timeout: 30_000 });
  };
  await visit("Antes da Suspensão", 202);
  const stored = async () =>
    Promise.all([`/contacts/${olga.id}`, "/contacts?per_page=100", "/deals", "/lead-forms", "/members"].map((path) => get(context, path)));
  const before = await stored();

  await page.goto(`/clientes/${olga.id}`);
  await expect(heading(page, olga.name)).toBeVisible();
  const typing = await context.newPage();
  await typing.goto("/clientes");
  await button(typing, "Novo cliente").first().click();
  const sheet = typing.getByRole("dialog", { name: "Novo cliente" });
  await sheet.getByLabel("Nome").fill("Texto Digitado");
  await sheet.getByLabel("WhatsApp").fill(newPhone());

  // The search below does see what is in a field.
  expect(await everything(typing)).toContain("Texto Digitado");

  changeSuspension("suspend", own.id);

  await test.step("what is being saved is refused, and nothing of the account stays on any tab", async () => {
    await sheet.getByRole("button", { name: "Salvar", exact: true }).click();
    await expect(heading(typing, "Conta suspensa")).toBeVisible();
    await expect(typing.getByText("O que você digitou não foi salvo.")).toBeVisible();
    await page.evaluate(() => void window.dispatchEvent(new Event("focus")));
    await expect(heading(page, "Conta suspensa")).toBeVisible();
    await expect(page).toHaveURL(`/clientes/${olga.id}`);
    for (const tab of [typing, page]) {
      const text = await everything(tab);
      for (const secret of [olga.name, "Antes da Suspensão", "Texto Digitado"]) expect(text).not.toContain(secret);
    }
  });

  await test.step("the API and the form of the site are closed", async () => {
    for (const path of [`/contacts/${olga.id}`, "/contacts", "/deals", "/lead-forms", "/members"]) {
      expect(await call(context, "GET", path), path).toMatchObject({ status: 403, body: { error: { code: "account_suspended" } } });
    }
    await visit("Durante a Suspensão", 404);
  });

  await test.step("the account of another, where she takes part, goes on", async () => {
    await page.getByRole("button", { name: new RegExp(`^${rui.account}`) }).click();
    await expect(page.getByRole("navigation", { name: "Principal" }).filter({ visible: true })).toBeVisible();
    await page.goto("/clientes");
    await expect(page.getByRole("link", { name: "Davi Inventado", exact: true }).filter({ visible: true })).toBeVisible();
    expect(await customersOf(context)).toEqual(["Davi Inventado"]);
    expect(await customersOf(ofRui)).toEqual(["Davi Inventado"]);
  });

  changeSuspension("lift", own.id);

  await test.step("given back, everything is there, and nothing of the days in between", async () => {
    await open();
    expect(await stored()).toEqual(before);
    await page.goto(`/clientes/${olga.id}`);
    await expect(heading(page, olga.name)).toBeVisible();
    await visit("Depois da Suspensão", 202);
    expect(await customersOf(context)).toEqual(["Antes da Suspensão", "Depois da Suspensão", olga.name]);
  });
});
