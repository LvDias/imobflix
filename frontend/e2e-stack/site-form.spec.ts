import { execFileSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
import { createServer } from "node:https";
import type { AddressInfo } from "node:net";
import type { Page, TestInfo } from "@playwright/test";
import { removeOwner, resetLimits, webUrl } from "./stack";
import { button, expect, get, newPhone, region, send, shownAccount, signUpOwner, test, type Schemas } from "./test";

// The form accepts only https sites with a domain, so the site is a real https server under an invented domain.
test.use({ ignoreHTTPSErrors: true, launchOptions: { args: ["--host-resolver-rules=MAP *.example 127.0.0.1"] } });

// One after the other: they send from the same address, and one of them uses up its limit.
test.describe.configure({ mode: "default" });

type Form = Schemas["LeadFormDto"];
type Served = { html: string; csp?: string };

const consent = "Autorizo a Corretora Exemplo a falar comigo sobre imóveis. Posso pedir a exclusão a qualquer momento.";
const received = "Recebemos seus dados. Entraremos em contato em breve.";
const status = (page: Page) => page.getByRole("status");

/** The site of the broker: every path of every *.example host answers with the page of that path. */
async function openSite(testInfo: TestInfo) {
  const [key, cert] = [testInfo.outputPath("key.pem"), testInfo.outputPath("cert.pem")];
  const request = ["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1", "-subj", "/CN=site.example"];
  execFileSync("openssl", [...request, "-keyout", key, "-out", cert], { stdio: "ignore" });
  const pages: Record<string, Served> = {};
  const asked: string[] = [];
  const server = createServer({ key: readFileSync(key), cert: readFileSync(cert) }, ({ url = "", method }, response) => {
    if (!url.startsWith("/favicon")) asked.push(`${method} ${url}`);
    const { html, csp } = pages[url.split("?")[0]] ?? { html: "" };
    response.setHeader("Content-Type", "text/html; charset=utf-8");
    if (csp) response.setHeader("Content-Security-Policy", csp);
    response.end(`<!doctype html><html lang="pt-BR"><title>Site inventado</title><h1>Fale com a gente</h1>${html}</html>`);
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address() as AddressInfo;
  return {
    pages,
    asked,
    address: (host: string) => `https://${host}.example:${port}`,
    close: () => {
      server.closeAllConnections();
      server.close();
    },
  };
}

const site = test.extend<{ site: Awaited<ReturnType<typeof openSite>> }>({
  site: async ({}, provide, testInfo) => {
    const opened = await openSite(testInfo);
    await provide(opened);
    opened.close();
  },
});

async function fillIn(page: Page, person: { name: string; whatsapp: string }) {
  await page.getByLabel("Nome", { exact: true }).fill(person.name);
  await page.getByLabel("WhatsApp com DDD").fill(person.whatsapp);
  await page.getByLabel(/Autorizo a/).check();
}

async function submit(page: Page, person: { name: string; whatsapp: string }) {
  await fillIn(page, person);
  await page.getByRole("button", { name: "Enviar" }).click();
}

/** The HTML exactly as the screen puts it on the clipboard. */
async function copyCode(page: Page) {
  await page.context().grantPermissions(["clipboard-read", "clipboard-write"], { origin: webUrl });
  await button(page, "Copiar código").click();
  await expect(button(page, "Copiado")).toBeVisible();
  const html = await page.evaluate(() => navigator.clipboard.readText());
  await expect(page.getByRole("textbox", { name: "Código do formulário" })).toHaveValue(html);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  return html;
}

async function createForm(page: Page, name: string, address: string) {
  await page.goto("/configuracoes/formularios");
  await button(page, "Novo formulário").click();
  const sheet = page.getByRole("dialog", { name: "Novo formulário" });
  await sheet.getByLabel("Nome", { exact: true }).fill(name);
  await sheet.getByRole("textbox", { name: "Endereços do site" }).fill(`${address}/contato`);
  await sheet.getByLabel("Texto de autorização").fill(consent);
  await sheet.getByRole("button", { name: "Salvar" }).click();
  await expect(page.getByText("Formulário criado. Agora copie o código e cole no seu site.")).toBeVisible();
  return copyCode(page);
}

const contactsOf = async (page: Page) =>
  (await get<Schemas["ContactSummaryDto"][]>(page.context(), "/contacts?per_page=100")).map(({ name }) => name).sort();

site("who fills in the form on another site becomes a customer and a card in Novo", async ({ page, context, newContext, site }) => {
  await signUpOwner(context, "Ana");
  const address = site.address("corretora");
  site.pages["/contato"] = { html: await createForm(page, "Contato do site", address) };
  const bia = { name: "Bia Inventada", whatsapp: newPhone() };
  const text = "Veja https://golpe.example <b>agora</b>";

  await test.step("the visitor sends the form", async () => {
    const visitor = await (await newContext()).newPage();
    await visitor.goto(`${address}/contato?utm_source=instagram&utm_campaign=lancamento`);
    await expect(visitor.getByLabel(/Autorizo a/)).not.toBeChecked();
    await visitor.getByLabel("Imóvel de interesse (opcional)").fill("Residencial Inventado");
    await visitor.getByLabel("Entrada disponível em reais (opcional)").fill("50.000,00");
    await visitor.getByLabel("Mensagem (opcional)").fill(text);
    const answer = visitor.waitForResponse((response) => response.request().method() === "POST");
    await submit(visitor, bia);
    const headers = await (await answer).allHeaders();
    expect((await answer).status()).toBe(202);
    expect(headers["access-control-allow-origin"]).toBe(address);
    expect(headers["access-control-allow-credentials"]).toBeUndefined();
    await expect(status(visitor)).toHaveText(received);
    await expect(visitor.getByLabel("Nome", { exact: true })).toHaveValue("");
    await submit(visitor, bia);
    await expect(status(visitor)).toHaveText(received);
  });

  await test.step("the customer and one card are there, with where they came from", async () => {
    await page.goto("/clientes");
    await expect(page.getByRole("link", { name: bia.name, exact: true }).filter({ visible: true })).toHaveCount(1);
    await page.goto("/negocios");
    await region(page, "Novo").getByRole("link", { name: bia.name }).click();
    const interest = region(page, "Dados do interesse");
    await expect(interest.getByText("Comprar", { exact: true }).first()).toBeVisible();
    await expect(interest.getByText("Residencial Inventado")).toBeVisible();
    await expect(interest.getByText("R$ 50.000,00")).toBeVisible();
    await expect(interest.getByText(text)).toBeVisible();
    await expect(interest.getByRole("link")).toHaveCount(0);
    await interest.getByRole("button", { name: "Dados da campanha" }).first().click();
    await expect(interest.getByText("lancamento").first()).toBeVisible();
  });

  const [contact, ...others] = await get<Schemas["ContactSummaryDto"][]>(context, "/contacts");
  expect(others).toEqual([]);
  const [{ id }, ...otherDeals] = await get<{ id: string }[]>(context, "/deals");
  expect(otherDeals).toEqual([]);
  expect((await get<Schemas["DealDto"]>(context, `/deals/${id}`)).leads).toHaveLength(2);
  const consents = await get<Schemas["ContactConsentDto"][]>(context, `/contacts/${contact.id}/consents`);
  expect(consents[0]).toMatchObject({ form_name: "Contato do site", text: consent, page_url: `${address}/contato` });

  await test.step("Início shows them first, until a conversation is noted, also with an earlier date", async () => {
    await page.goto("/");
    const waiting = region(page, "Contatos novos pelo site (1)");
    await expect(waiting.getByText(bia.name, { exact: true })).toBeVisible();
    await expect(waiting.getByText(/^Espera há/)).toBeVisible();
    await send(context, "POST", "/activities", { deal_id: id, kind: "call", occurred_at: "2026-01-02T12:00:00Z", text: "Conversa inventada" });
    await page.reload();
    await expect(region(page, /^Para hoje/)).toBeVisible();
    await expect(page.locator("[data-loading]")).toHaveCount(0);
    await expect(page.getByRole("region", { name: /^Contatos novos/ })).toHaveCount(0);
  });
});

site("only the listed site and the current key of a form that is on are accepted", async ({ page, context, newContext, site }) => {
  await signUpOwner(context, "Ana");
  const address = site.address("corretora");
  const oldHtml = await createForm(page, "Contato do site", address);
  site.pages["/contato"] = { html: oldHtml };
  const visitor = await (await newContext()).newPage();
  const readForm = async () => (await get<Form[]>(context, "/lead-forms"))[0];
  const oldKey = (await readForm()).key;
  const answerTo = async (key: string, origin: string) => {
    const response = await visitor.request.fetch(`${webUrl}/api/public/lead-forms/${key}/leads`, {
      method: "OPTIONS",
      headers: { Origin: origin, "Access-Control-Request-Method": "POST" },
    });
    return { status: response.status(), allowed: response.headers()["access-control-allow-origin"] };
  };
  const post = async (key: string, headers: Record<string, string>, change = {}) => {
    const data = {
      submission_id: randomUUID(),
      name: "Envio Direto",
      whatsapp: newPhone(),
      consent: true,
      consent_version: 1,
      page_url: `${address}/contato`,
      ...change,
    };
    const response = await visitor.request.post(`${webUrl}/api/public/lead-forms/${key}/leads`, { headers, data });
    return response.status();
  };
  const refuse = async (from: string, name: string) => {
    await visitor.goto(`${from}/contato`);
    await submit(visitor, { name, whatsapp: newPhone() });
    await expect(status(visitor)).toHaveText(/^Não foi possível enviar/);
    await expect(visitor.getByLabel("Nome", { exact: true })).toHaveValue(name);
  };
  const accept = async (name: string) => {
    await visitor.goto(`${address}/contato`);
    await submit(visitor, { name, whatsapp: newPhone() });
    await expect(status(visitor)).toHaveText(received);
  };

  await test.step("a site that is not in the form", async () => {
    await refuse(site.address("outro-site"), "Site Fora da Lista");
    expect(await answerTo(oldKey, site.address("outro-site"))).toEqual({ status: 403, allowed: undefined });
    expect(await answerTo(oldKey, address)).toEqual({ status: 204, allowed: address });
    expect(await post(oldKey, { Origin: site.address("outro-site") })).toBe(403);
    expect(await post(oldKey, {})).toBe(403);
    expect(await post(randomUUID(), { Origin: address })).toBe(404);
    expect(await post(oldKey, { Origin: address }, { consent: false })).toBe(422);
    expect(await contactsOf(page)).toEqual([]);
  });

  await test.step("a new consent text keeps the old code working", async () => {
    await button(page, /^Editar/).click();
    await page.getByLabel("Texto de autorização").fill(`${consent} Texto novo.`);
    await page.getByRole("dialog").getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText(/^O código do site mudou\. Copie e cole de novo\./)).toBeVisible();
    expect(await copyCode(page)).toContain("Texto novo.");
    await accept("Texto Antigo");
    const [{ id }] = await get<{ id: string }[]>(context, "/contacts");
    const consents = await get<Schemas["ContactConsentDto"][]>(context, `/contacts/${id}/consents`);
    expect(consents.map(({ text }) => text)).toEqual([consent]);
  });

  await test.step("a replaced key stops the old code at once", async () => {
    await button(page, /^Mais ações/).click();
    await button(page, /^Trocar chave/).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Trocar chave" }).click();
    await expect(page.getByText(/^A chave foi trocada e o código antigo parou de funcionar\./)).toBeVisible();
    const html = await copyCode(page);
    await refuse(address, "Chave Antiga");
    expect(await answerTo(oldKey, address)).toEqual({ status: 404, allowed: undefined });
    expect(await post(oldKey, { Origin: address })).toBe(404);
    site.pages["/contato"] = { html };
    await accept("Chave Nova");
  });

  await test.step("a form that is off answers like an unknown key", async () => {
    await button(page, /^Desligar/).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Desligar" }).click();
    await expect(page.getByText("Formulário desligado.")).toBeVisible();
    await refuse(address, "Formulário Desligado");
    const { key } = await readForm();
    expect(await answerTo(key, address)).toEqual({ status: 404, allowed: undefined });
    expect(await post(key, { Origin: address })).toBe(404);
    await button(page, /^Ligar/).click();
    await expect(page.getByText("Formulário ligado.")).toBeVisible();
    await accept("Ligado de Novo");
  });

  expect(await contactsOf(page)).toEqual(["Chave Nova", "Ligado de Novo", "Texto Antigo"]);
});

site("the listed site can read every refusal, and nobody else can", async ({ page, context, newContext, site }) => {
  await signUpOwner(context, "Ana");
  const address = site.address("corretora");
  site.pages["/contato"] = { html: await createForm(page, "Contato do site", address) };
  const [{ key }] = await get<Form[]>(context, "/lead-forms");
  const account = (await shownAccount(context))["X-Workspace-Id"];
  const visitor = await (await newContext()).newPage();
  await visitor.goto(`${address}/contato`);
  const answerTo = async (form: string, origin: string) => {
    const response = await visitor.request.post(`${webUrl}/api/public/lead-forms/${form}/leads`, {
      headers: { Origin: origin },
      data: {
        submission_id: randomUUID(),
        name: "Envio Direto",
        whatsapp: newPhone(),
        consent: true,
        consent_version: 1,
        page_url: `${address}/contato`,
      },
    });
    return { status: response.status(), allowed: response.headers()["access-control-allow-origin"] };
  };
  const refuses = async (whatsapp: string, expected: number, says: string) => {
    const answer = visitor.waitForResponse((response) => response.request().method() === "POST");
    await submit(visitor, { name: "Bia Inventada", whatsapp });
    const response = await answer;
    expect(response.status()).toBe(expected);
    expect((await response.allHeaders())["access-control-allow-origin"]).toBe(address);
    await expect(status(visitor)).toHaveText(says);
  };

  await test.step("without the header: an unknown form and another site", async () => {
    expect(await answerTo(randomUUID(), address)).toEqual({ status: 404, allowed: undefined });
    expect(await answerTo(key, site.address("outro-site"))).toEqual({ status: 403, allowed: undefined });
  });

  await test.step("422", () => refuses("123", 422, "Confira o nome, o WhatsApp com DDD e o e-mail."));

  await test.step("429", async () => {
    // Again if another test started the limits over halfway.
    await expect(async () => {
      const answers = await Promise.all(Array.from({ length: 6 }, () => answerTo(key, address)));
      expect(answers).toContainEqual({ status: 429, allowed: address });
    }).toPass();
    resetLimits();
  });

  await test.step("500", async () => {
    removeOwner(account);
    await refuses(newPhone(), 500, "Não foi possível enviar agora. Tente de novo mais tarde.");
  });
});

site("what each lead was shown is kept with it, whatever the form shows later", async ({ page, context, newContext, site }) => {
  await signUpOwner(context, "Ana");
  const address = site.address("corretora");
  const policy = `${address}/privacidade`;
  const bia = { name: "Bia Inventada", whatsapp: newPhone() };
  const visitor = await (await newContext()).newPage();
  const readForm = async () => (await get<Form[]>(context, "/lead-forms"))[0];
  const readConsents = async () => {
    const [{ id }, ...others] = await get<Schemas["ContactSummaryDto"][]>(context, "/contacts");
    expect(others).toEqual([]);
    return { id, consents: await get<Schemas["ContactConsentDto"][]>(context, `/contacts/${id}/consents`) };
  };
  const sendAs = async (html: string, notice: string) => {
    site.pages["/contato"] = { html };
    // With the same address and a "#", the browser would stay on the page of before.
    await visitor.goto("about:blank");
    await visitor.goto(`${address}/contato?utm_source=instagram&email=bia@example.com#formulario`);
    await expect(visitor.getByText(notice, { exact: true })).toBeVisible();
    resetLimits(); // one address sends 5 an hour, and other tests send from it too
    const sentAt = Date.now();
    await submit(visitor, bia);
    await expect(status(visitor)).toHaveText(received);
    const { id, consents } = await readConsents();
    expect(Math.abs(Date.parse(consents[0].accepted_at) - sentAt)).toBeLessThan(30_000);
    return { id, consents };
  };
  const shown = (form: Form) => ({
    consent_version: form.consent_version,
    text: form.consent_text,
    notice: form.notice,
    policy_url: form.policy_url,
    page_url: `${address}/contato`,
    form_name: "Contato do site",
  });

  const firstHtml = await createForm(page, "Contato do site", address);
  const first = await readForm();
  const notice = first.notice ?? "";
  expect([first.consent_version, notice.length > 0, first.policy_url ?? null]).toEqual([1, true, null]);
  const [firstConsent, ...none] = (await sendAs(firstHtml, notice)).consents;
  expect(none).toEqual([]);
  expect(firstConsent).toMatchObject(shown(first));

  await button(page, /^Editar/).click();
  await page.getByLabel("Link da sua política de privacidade (opcional)").fill(policy);
  await page.getByRole("dialog").getByRole("button", { name: "Salvar" }).click();
  await expect(page.getByText(/^O código do site mudou\. Copie e cole de novo\./)).toBeVisible();
  const secondHtml = await copyCode(page);
  const second = await readForm();
  expect([second.consent_version, second.policy_url]).toEqual([2, policy]);
  const [secondConsent, ...older] = (await sendAs(secondHtml, notice)).consents;
  await expect(visitor.getByRole("link", { name: /^Política de privacidade/ })).toHaveAttribute("href", policy);
  expect(secondConsent).toMatchObject(shown(second));
  expect(older).toEqual([firstConsent]);

  // A code changed by hand: a number the form never had, and the whole address of the page.
  const changed = secondHtml
    .replace('data-version="2"', 'data-version="999"')
    .replace("page_url: location.origin + location.pathname", "page_url: location.href");
  expect(changed).toContain('data-version="999"');
  expect(changed).toContain("page_url: location.href");
  const { id, consents } = await sendAs(changed, notice);
  const [unknown, ...known] = consents;
  expect(unknown).toMatchObject({ page_url: `${address}/contato`, form_name: "Contato do site" });
  expect([unknown.consent_version ?? null, unknown.text ?? null, unknown.notice ?? null, unknown.policy_url ?? null]).toEqual([null, null, null, null]);
  expect(known).toEqual([secondConsent, firstConsent]);

  await page.goto(`/clientes/${id}`);
  const origin = region(page, "Perfil e origem");
  await expect(origin.getByRole("listitem").filter({ hasText: /^Autorização pelo site em/ })).toHaveCount(2);
  await expect(origin.getByText(`na página ${address}/contato.`)).toHaveCount(2);
  await expect(origin.getByText("Autorização sem comprovante", { exact: true })).toHaveCount(1);
});

site("without its script the form sends nothing and leaves nothing in the address", async ({ page, context, browser, site }) => {
  await signUpOwner(context, "Ana");
  const address = site.address("corretora");
  const html = await createForm(page, "Contato do site", address);
  site.pages["/sem-script"] = { html: html.replace(/<script>[\s\S]*<\/script>/, "") };
  site.pages["/bloqueado"] = { html, csp: "script-src 'none'" };
  site.pages["/desligado"] = { html };
  expect(site.pages["/sem-script"].html).not.toContain("script>");

  for (const path of ["/sem-script", "/bloqueado", "/desligado"]) {
    await test.step(path, async () => {
      // Opened by hand: the blocked script is a CSP message, which newContext takes for a defect.
      const visitorContext = await browser.newContext({ javaScriptEnabled: path !== "/desligado" });
      const visitor = await visitorContext.newPage();
      const sent: string[] = [];
      visitor.on("request", (request) => sent.push(request.url()));
      await visitor.goto(`${address}${path}`);
      await fillIn(visitor, { name: "Caio Inventado", whatsapp: "11999990000" });
      await expect(visitor.getByRole("button", { name: "Enviar" })).toBeDisabled();
      await visitor.getByLabel("WhatsApp com DDD").press("Enter");
      await visitor.waitForTimeout(500);
      expect(visitor.url()).toBe(`${address}${path}`);
      expect(sent.filter((url) => !url.endsWith("/favicon.ico"))).toEqual([`${address}${path}`]);
      await visitorContext.close();
    });
  }
  expect(site.asked).toEqual(["GET /sem-script", "GET /bloqueado", "GET /desligado"]);
  expect(await contactsOf(page)).toEqual([]);
});
