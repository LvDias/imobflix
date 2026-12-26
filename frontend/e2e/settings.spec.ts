import type { Locator, Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { allowClipboard } from "./clipboard";
import { expect, owner, successStatus, test } from "./test";

type Schemas = components["schemas"];

const id = (end: string) => `0193e0a0-0000-7000-8000-0000000000${end}`;
const longName = "Etapa com nome comprido de 40 caracteres";
const stage = (end: string, name: string, kind: Schemas["StageKindDto"] = "open") => ({ id: id(end), name, kind });
const siteForm: Schemas["ListedLeadFormDto"] = {
  id: id("f0"),
  version: 1,
  key: id("f1"),
  name: "Página inicial do site com um nome bem comprido",
  intent: "buy",
  sites: ["https://www.sitedeexemplo.com.br", "https://sitedeexemplo.com.br"],
  is_active: true,
  consent_text: `Autorizo o uso destes dados para "falar comigo" & <nada mais>.`,
  consent_version: 4,
  notice: "Com o envio, também ficam guardados o endereço desta página e a campanha que trouxe você até ela.",
  is_notice_current: true,
  policy_url: "https://www.sitedeexemplo.com.br/privacidade",
  policy_name: "Ana Imóveis",
  has_old_code: false,
};

async function serve(page: Page, { empty = false, old = false } = {}) {
  let stages = [
    stage("a0", "Novo", "new"),
    stage("a1", "Em contato"),
    stage("a2", longName),
    stage("a3", "Documentação", "documentation"),
    stage("a4", "Fechado", "closed"),
    stage("a5", "Perdido", "lost"),
  ];
  let labels: Schemas["LabelUsageDto"][] = empty
    ? []
    : [
        { id: id("b0"), name: "VIP", color: "blue", contacts: 3, deals: 1 },
        { id: id("b1"), name: "Etiqueta com nome comprido de 40 letras.", color: "mustard", contacts: 0, deals: 0 },
      ];
  const first = old ? { ...siteForm, notice: null, is_notice_current: false, has_old_code: true } : siteForm;
  let forms = empty ? [] : [first, { ...siteForm, id: id("f2"), name: "Vendas", intent: "sell" as const, is_active: false }];
  await page.route(/\/api\/(stages|labels|lead-forms)([/?].*)?$/, (route) => {
    const request = route.request();
    const [, resource, target] = new URL(request.url()).pathname.split("/").slice(1);
    const method = request.method();
    const refuse = (status: number, message: string) =>
      route.fulfill({ status, json: { error: { code: "refused", message, field: null } } });
    if (resource === "stages") {
      if (method === "PUT") {
        const ids: string[] = request.postDataJSON().stage_ids;
        stages = [stages[0], ...ids.map((id) => stages.find((stage) => stage.id === id)!), ...stages.slice(-2)];
      }
      if (method === "DELETE" && target === id("a1")) {
        return refuse(409, "Esta etapa tem 4 negócios. Mova-os para outra etapa antes de remover.");
      }
      if (method === "DELETE") stages = stages.filter(({ id }) => id !== target);
      return route.fulfill({ json: { data: stages } });
    }
    if (resource === "labels") {
      if (method === "POST") labels = [...labels, { ...request.postDataJSON(), id: id("b9"), contacts: 0, deals: 0 }];
      if (method === "DELETE") labels = labels.filter(({ id }) => id !== target);
      return route.fulfill({ status: successStatus(request), json: { data: labels } });
    }
    if (method === "PATCH") {
      const { notice, is_notice_current } = siteForm;
      const renewed = request.postDataJSON().update_notice ? { notice, is_notice_current, consent_version: 5 } : {};
      forms = [{ ...forms[0], ...request.postDataJSON(), ...renewed, version: 2 }, ...forms.slice(1)];
    }
    if (method === "POST") forms = [{ ...siteForm, ...request.postDataJSON() }];
    if (method !== "GET") return route.fulfill({ json: { data: forms[0] } });
    return route.fulfill({ json: { data: forms, meta: { page: 1, per_page: 20, total: forms.length } } });
  });
}

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(`/configuracoes/${path}`);
}

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });

for (const width of [320, 360, 768, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    const at = `${width}px ${colorScheme}`;
    test(`the stage that the captor sees has no axe violations at ${at}`, async ({ page }) => {
      const workspaces = owner.workspaces?.map((account) => ({ ...account, kind: "agency" }));
      await page.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, properties_enabled: true, workspaces } } }));
      const simple = ["received", "in_contact", "documentation", "closed", "not_advanced"];
      const names = ["Novo", longName, "Documentação", "Fechado", "Perdido"];
      const kinds = ["new", "open", "documentation", "closed", "lost"] as const;
      let stages = names.map((name, index) => ({ ...stage(`a${index}`, name, kinds[index]), simple_stage: simple[index] }));
      await page.route(/\/api\/stages(\/.*)?$/, (route) => {
        if (route.request().method() === "GET") return route.fulfill({ json: { data: stages } });
        stages = stages.map((one, index) => (index === 1 ? { ...one, ...route.request().postDataJSON() } : one));
        return route.fulfill({ json: { data: stages[1] } });
      });
      await open(page, "funil", width, colorScheme);
      await expect(page.getByText("Para o captador: Em contato")).toBeVisible();
      if (width < 768) await button(page, `Opções de ${longName}`).click();
      await expectAccessible(page, width);
      const change = button(page, `Alterar etapa do captador em ${longName}`);
      if (width < 768) {
        // The label does not wrap: it takes both columns, inside itself and inside the row.
        const [box, row] = [await change.boundingBox(), await page.getByRole("listitem").filter({ has: change }).boundingBox()];
        expect(await change.evaluate((element) => element.scrollWidth <= element.clientWidth)).toBe(true);
        expect(box!.x + box!.width).toBeLessThanOrEqual(row!.x + row!.width);
        expect(box!.width).toBeGreaterThan(row!.width / 2);
      }
      await change.click();
      await page.getByRole("radio", { name: "Proposta" }).click();
      await expectAccessible(page, width);
      await page.getByRole("dialog").getByRole("button", { name: "Salvar" }).click();
      await expect(page.getByText("Para o captador: Proposta")).toBeVisible();
      await expect(change).toBeFocused();
    });
  }
}

for (const width of [360, 768, 1024, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    const at = `${width}px ${colorScheme}`;

    test(`stages and labels have no axe violations at ${at}`, async ({ page }) => {
      await serve(page);
      await open(page, "funil", width, colorScheme);
      await expect(page.getByText("VIP")).toBeVisible();
      if (width < 768) await button(page, "Opções de Em contato").click();
      await expectAccessible(page, width);
      await button(page, "Remover Em contato").click();
      await expectAccessible(page, width);
      await button(page, "Remover etapa").click();
      await expect(page.getByRole("link", { name: "Ver negócios da etapa Em contato" })).toBeVisible();
      await button(page, "Renomear Em contato").click();
      await page.getByRole("textbox", { name: "Nome da etapa" }).fill("");
      await page.keyboard.press("Enter");
      await expect(page.getByText("Dê um nome à etapa.")).toBeVisible();
      await expectAccessible(page, width);
      await button(page, "Nova etiqueta").click();
      await page.getByRole("dialog").getByRole("button", { name: "Salvar" }).click();
      await expect(page.getByText("Dê um nome à etiqueta.")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`site forms have no axe violations at ${at}`, async ({ page }) => {
      await serve(page);
      await open(page, "formularios", width, colorScheme);
      await expect(page.getByText("Desligado")).toBeVisible();
      await expectAccessible(page, width);
      await button(page, `Ver código ${siteForm.name}`).click();
      await expect(page.getByRole("textbox", { name: "Código do formulário" })).toBeVisible();
      await expectAccessible(page, width);
      await page.keyboard.press("Escape");
      await button(page, "Novo formulário").click();
      await page.getByRole("dialog").getByRole("button", { name: "Salvar" }).click();
      await expect(page.getByText("Dê um nome ao formulário.")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`a site form with an old code has no axe violations at ${at}`, async ({ page }) => {
      await serve(page, { old: true });
      await open(page, "formularios", width, colorScheme);
      await expect(page.getByText(/^Nos últimos 30 dias, podem ter chegado envios de um código antigo\./)).toBeVisible();
      await expectAccessible(page, width);
      await button(page, `Editar ${siteForm.name}`).click();
      await button(page, "Ver o texto sugerido").click();
      await expectAccessible(page, width);
      await page.keyboard.press("Escape");
      await button(page, `Incluir o aviso de privacidade ${siteForm.name}`).click();
      await expectAccessible(page, width);
      await button(page, "Incluir aviso").click();
      const notice = page.getByText(/^O código do site mudou\./);
      await expect(notice).toBeFocused();
      await expect(page.getByRole("textbox", { name: "Código do formulário" })).toHaveValue(/Como o Imobflix trata os dados/);
      await expectAccessible(page, width);
    });

    test(`empty, failed and forbidden have no axe violations at ${at}`, async ({ page }) => {
      await serve(page, { empty: true });
      await open(page, "funil", width, colorScheme);
      await expect(page.getByText(/^Nenhuma etiqueta ainda/)).toBeVisible();
      await expectAccessible(page, width);
      await page.goto("/configuracoes/formularios");
      await expect(page.getByText("Nenhum formulário ainda")).toBeVisible();
      await expectAccessible(page, width);
      await page.route("**/api/lead-forms?*", (route) => route.fulfill({ status: 404, json: {} }));
      await page.reload();
      await expect(page.getByText("Não foi possível carregar seus formulários.")).toBeVisible();
      await expectAccessible(page, width);
      const workspace = { ...owner.workspace, permissions: ["finance:access"] };
      await page.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, workspace } } }));
      await page.reload();
      await expect(page.getByText("Você não tem permissão para ver esta página.")).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

test("a stage moves by keyboard and keeps the focus on the button", async ({ page }) => {
  await serve(page);
  await open(page, "funil", 1280);
  const down = button(page, "Descer Em contato");
  await down.press("Enter");
  await expect(page.getByText("Em contato, posição 3 de 6.")).toBeAttached();
  await expect(down).toBeFocused();
  await down.press("Enter");
  await expect(page.getByText("Em contato, posição 4 de 6.")).toBeAttached();
  await expect(down).toBeFocused();
  await expect(down).toHaveAttribute("aria-disabled", "true");
});

test("removing a stage takes the focus to the next row, and a label is made by keyboard", async ({ page }) => {
  await serve(page);
  await open(page, "funil", 1280);
  await button(page, `Remover ${longName}`).press("Enter");
  await button(page, "Remover etapa").press("Enter");
  await expect(page.getByRole("listitem").filter({ hasText: "Documentação" })).toBeFocused();

  await button(page, "Nova etiqueta").press("Enter");
  await page.getByRole("textbox", { name: "Nome", exact: true }).fill("Lançamento");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("radio", { name: "Cinza" })).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("radio", { name: "Vermelho" })).toBeChecked();
  await page.keyboard.press("Escape");
  await button(page, "Continuar editando").press("Enter");
  await page.getByRole("dialog").getByRole("button", { name: "Salvar" }).press("Enter");
  await expect(button(page, "Editar Lançamento")).toBeVisible();
  await expect(button(page, "Nova etiqueta")).toBeFocused();
});

test("the link of the label picker lands on the labels", async ({ page }) => {
  await serve(page);
  await open(page, "funil#etiquetas", 360);
  await expect(page.getByRole("heading", { name: "Etiquetas", exact: true })).toBeFocused();
  await expect(page.getByRole("heading", { name: "Etiquetas", exact: true })).toBeInViewport();
});

// http, as the Imobflix of these tests: from an https page, WebKit sends nothing to an http address, not even localhost.
const siteOrigin = "http://www.sitedeexemplo.com.br";
const siteUrl = `${siteOrigin}/contato`;

const once = (html: string) => html;
const withoutScript = (html: string) => html.replace(/<script>[^]*<\/script>/, "");
const twice = (html: string) => `${html}\n${html}`;

async function pasteIntoSite(page: Page, form: string, paste = once, headers: Record<string, string> = {}) {
  await allowClipboard(page.context());
  await serve(page);
  await open(page, "formularios", 1280);
  await button(page, `Ver código ${form}`).click();
  await button(page, "Copiar código").click();
  await expect(button(page, "Copiado")).toBeVisible();
  const html = await page.evaluate(() => navigator.clipboard.readText());
  const answers = [500, 202, 429, 422];
  const sent: { url: string; origin?: string; cookie?: string; body: Record<string, unknown> }[] = [];
  const site = await page.context().newPage();
  await site.route("**/api/public/lead-forms/**", async (route) => {
    const request = route.request();
    const { origin, cookie } = await request.allHeaders();
    sent.push({ url: request.url(), origin, cookie, body: request.postDataJSON() });
    await route.fulfill({
      status: answers[sent.length - 1] ?? 202,
      headers: { "Access-Control-Allow-Origin": origin },
      json: { data: { received: true } },
    });
  });
  await site.route(`${siteOrigin}/**`, (route) =>
    route.fulfill({
      contentType: "text/html; charset=utf-8",
      headers,
      body: `<!doctype html><html lang="pt-BR"><title>Site de exemplo</title><main><h1>Contato</h1>\n${paste(html)}\n</main></html>`,
    }),
  );
  await site.goto(`${siteUrl}?utm_source=instagram&utm_campaign=verao&email=ana@exemplo.com#form`);
  return { site, sent };
}

test("the exact code works on another origin: labels, consent, retry and answers", async ({ page, baseURL }) => {
  const { site, sent } = await pasteIntoSite(page, siteForm.name);
  const consent = site.getByRole("checkbox", { name: siteForm.consent_text });
  const send = site.getByRole("button", { name: "Enviar" });
  await expect(consent).not.toBeChecked();
  await expect(site.getByText(siteForm.notice!)).toBeVisible();
  const ours = site.getByRole("link", { name: "Como o Imobflix trata os dados (abre em nova aba)" });
  await expect(ours).toHaveAttribute("href", `${baseURL}/privacidade`);
  const [policy] = await Promise.all([
    site.waitForEvent("popup"),
    site.getByRole("link", { name: "Política de privacidade de Ana Imóveis (abre em nova aba)" }).click(),
  ]);
  await policy.close();
  await expect(consent).not.toBeChecked();
  await expect(site.getByRole("textbox")).toHaveCount(7);
  await expect(site.getByLabel("Não preencha")).toHaveAttribute("tabindex", "-1");

  await site.getByLabel("Nome").fill("Bia Inventada");
  await site.getByLabel("WhatsApp com DDD").fill("(62) 99999-0000");
  await site.getByLabel("Entrada disponível em reais (opcional)").fill("R$ 50.000,00");
  await site.getByLabel("Parcela desejada em reais (opcional)").fill("2500");
  await send.click();
  expect(sent).toEqual([]);

  await consent.check();
  await send.click();
  const status = site.getByRole("status");
  await expect(status).toHaveText("Não foi possível enviar agora. Tente de novo mais tarde.");
  await expect(status).toBeFocused();
  await expect(site.getByLabel("Nome")).toHaveValue("Bia Inventada");
  await send.click();
  await expect(status).toHaveText("Recebemos seus dados. Entraremos em contato em breve.");
  await expect(site.getByLabel("Nome")).toHaveValue("");
  await expect(consent).not.toBeChecked();

  expect(sent[0].url).toBe(`${baseURL}/api/public/lead-forms/${siteForm.key}/leads`);
  expect(sent[0].origin).toBe(siteOrigin);
  expect(sent[0].cookie).toBeUndefined();
  expect(sent[0].body).toEqual({
    submission_id: expect.stringMatching(/^[\da-f]{8}-[\da-f]{4}-4[\da-f]{3}-[89ab][\da-f]{3}-[\da-f]{12}$/),
    name: "Bia Inventada",
    whatsapp: "(62) 99999-0000",
    email: null,
    property_of_interest: null,
    down_payment_cents: 5_000_000,
    desired_installment_cents: 250_000,
    message: null,
    website: null,
    consent: true,
    consent_version: 4,
    page_url: siteUrl,
    campaign: "verao",
    utm_source: "instagram",
    utm_medium: null,
    utm_campaign: "verao",
    utm_term: null,
    utm_content: null,
  });
  expect(sent[1].body).toEqual(sent[0].body);

  for (const message of ["Muitos envios. Tente de novo mais tarde.", "Confira o nome, o WhatsApp com DDD e o e-mail."]) {
    await site.getByLabel("Nome").fill("Caio Inventado");
    await site.getByLabel("WhatsApp com DDD").fill("62999990001");
    await consent.check();
    await send.click();
    await expect(status).toHaveText(message);
  }
  expect(sent[2].body.submission_id).not.toBe(sent[0].body.submission_id);
  expect(sent[3].body.submission_id).toBe(sent[2].body.submission_id);
});

async function fill(form: Locator, name: string) {
  await form.getByLabel("Nome").fill(name);
  await form.getByLabel("WhatsApp com DDD").fill("62999990000");
  await form.getByRole("checkbox").check();
}

for (const [reason, paste, headers] of [
  ["was removed", withoutScript, {}],
  ["is refused by the site", once, { "Content-Security-Policy": "script-src 'none'" }],
] as const) {
  test(`nothing goes to the address when the script ${reason}`, async ({ page }) => {
    const { site, sent } = await pasteIntoSite(page, siteForm.name, paste, headers);
    const address = site.url();
    const form = site.locator("form");
    await fill(form, "Bia Inventada");
    await form.getByLabel("Nome").press("Enter");
    const send = form.getByRole("button", { name: "Enviar" });
    await expect(send).toBeDisabled();
    await send.click({ force: true });
    await site.waitForTimeout(300);
    expect(site.url()).toBe(address);
    expect(sent).toEqual([]);
  });
}

test("the code pasted twice works in both places and keeps the address", async ({ page }) => {
  const { site, sent } = await pasteIntoSite(page, siteForm.name, twice);
  const address = site.url();
  const [first, second] = [site.locator("form").nth(0), site.locator("form").nth(1)];
  await second.getByText("WhatsApp com DDD").click();
  await expect(second.getByLabel("WhatsApp com DDD")).toBeFocused();
  await fill(second, "Bia Inventada");
  await second.getByLabel("Nome").press("Enter");
  await expect(second.getByRole("status")).toHaveText("Não foi possível enviar agora. Tente de novo mais tarde.");
  await expect(first.getByRole("checkbox")).not.toBeChecked();
  await fill(first, "Caio Inventado");
  await first.getByRole("button", { name: "Enviar" }).click();
  await expect(first.getByRole("status")).toHaveText("Recebemos seus dados. Entraremos em contato em breve.");
  expect(sent.map(({ body }) => body.name)).toEqual(["Bia Inventada", "Caio Inventado"]);
  expect(sent[1].body.submission_id).not.toBe(sent[0].body.submission_id);
  expect(site.url()).toBe(address);
});

test("the code for who sells asks for no money", async ({ page }) => {
  const { site } = await pasteIntoSite(page, "Vendas");
  await expect(site.getByLabel("Imóvel que quer vender (opcional)")).toBeVisible();
  await expect(site.getByText("em reais")).toHaveCount(0);
});

for (const width of [360, 768, 1280]) {
  for (const reducedMotion of ["reduce", "no-preference"] as const) {
    for (const delay of [0, 40, 300]) {
      test(`the new key takes the focus into the sheet at ${width}px, ${reducedMotion}, ${delay} ms`, async ({ page }) => {
        await serve(page);
        await page.route("**/api/lead-forms/*/key", async (route) => {
          await new Promise((resolve) => setTimeout(resolve, delay));
          await route.fulfill({ json: { data: { ...siteForm, key: id("f9"), version: 2 } } });
        });
        await open(page, "formularios", width);
        await page.emulateMedia({ reducedMotion });
        await button(page, `Mais ações ${siteForm.name}`).press("Enter");
        await button(page, `Trocar chave ${siteForm.name}`).press("Enter");
        await button(page, "Trocar chave").press("Enter");
        const notice = page.getByText(/^A chave foi trocada/);
        await expect(notice).toBeFocused();
        await page.waitForTimeout(400);
        await expect(notice).toBeFocused();
        await expect(page.getByRole("textbox", { name: "Código do formulário" })).toHaveValue(/0000000000f9/);
        await page.keyboard.press("Escape");
        await expect(button(page, `Trocar chave ${siteForm.name}`)).toBeFocused();
      });
    }
  }
}

for (const width of [360, 1280]) {
  test(`the notice of a late key closes by pointer and keeps the open sheet at ${width}px`, async ({ page }) => {
    await serve(page);
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    await page.route("**/api/lead-forms/*/key", async (route) => {
      await held;
      await route.fulfill({ json: { data: { ...siteForm, key: id("f9"), version: 2 } } });
    });
    await open(page, "formularios", width);
    await button(page, `Mais ações ${siteForm.name}`).click();
    await button(page, `Trocar chave ${siteForm.name}`).click();
    await button(page, "Trocar chave").click();
    await button(page, "Novo formulário").click();
    const name = page.getByRole("textbox", { name: "Nome", exact: true });
    await name.fill("Digitado");
    release();
    const notice = page.getByText(/^A chave de .* foi trocada/);
    await expect(notice).toBeVisible();
    for (const covered of ["Salvar", "Cancelar"]) await button(page, covered).click({ trial: true, timeout: 5_000 });
    await button(page, "Entendi").click({ timeout: 5_000 });
    await expect(notice).toHaveCount(0);
    await expect(page.getByRole("alertdialog")).toHaveCount(0);
    await expect(name).toHaveValue("Digitado");
  });
}

test("closing a changed form asks first", async ({ page }) => {
  await serve(page);
  await open(page, "formularios", 360);
  const edit = button(page, `Editar ${siteForm.name}`);
  await edit.press("Enter");
  await page.getByRole("textbox", { name: "Nome", exact: true }).fill("Outro nome");
  await page.keyboard.press("Escape");
  await button(page, "Descartar").press("Enter");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(edit).toBeFocused();
});
