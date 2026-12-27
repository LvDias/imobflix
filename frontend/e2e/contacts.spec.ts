import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { dealCounts } from "./deal-counts";
import { expectAccessible } from "./axe";
import { expectInReach, expectNothingLost, largeText, settled } from "./large-text";
import { expect, owner, test } from "./test";
import { openRecordRows } from "./record-rows";

test.beforeEach(({ context }) => openRecordRows(context));

type Schemas = components["schemas"];

const longName = "Bia Inventada de Sobrenome Bastante Comprido Para Caber";
const vip = { id: "0193e0a0-0000-7000-8000-0000000000e1", name: "VIP", color: "blue", contacts: 1, deals: 0 };
const bia: Schemas["ContactDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000b1",
  version: 3,
  contact_type: "person",
  name: longName,
  whatsapp: "+5562999990000",
  email: "bia.inventada.com.endereco.comprido@exemplo.com",
  document: { type: "cpf", ending: "25" },
  rg: { ending: "67" },
  rg_issuer: "SSP-GO",
  birth_date: "1985-03-12",
  age: 41,
  marital_status: "married",
  profession: "Arquiteta",
  zip_code: "74000000",
  street: "Rua Exemplo",
  number: "10",
  complement: null,
  district: "Centro",
  city: "Goiânia",
  state: "GO",
  profiles: ["buyer", "investor"],
  labels: [{ id: vip.id, name: vip.name, color: vip.color }],
  source: "agency_list",
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
  external_reference: null,
  notes: "Gosta de varanda.",
};
const consents = Array.from({ length: 21 }, (_, index): Schemas["ContactConsentDto"] => ({
  accepted_at: `2026-12-${String(23 - index).padStart(2, "0")}T15:00:00Z`,
  form_name: "Página inicial",
  consent_version: index ? 2 : null,
  page_url: `https://www.sitedeexemplo.com.br/${"imovel".repeat(12)}?origem=campanha`,
}));
const deal = {
  id: "0193e0a0-0000-7000-8000-0000000000d1",
  property_title: "Apartamento Exemplo no Residencial Inventado",
  stage_id: "visita",
  value_cents: 35_000_000,
  updated_at: "2026-12-01T15:00:00Z",
  customer: { contact_id: bia.id, name: longName },
  parties: [{ contact_id: bia.id, role: "buyer", name: longName, whatsapp: bia.whatsapp, is_main: true }],
};

async function serve(page: Page, { total = 45 } = {}) {
  const addresses: string[] = [];
  const searches: unknown[] = [];
  let contact = bia;
  let files = ["primeiro", "segundo"].map((name) => ({
    id: name,
    kind: "contract",
    file_name: `${name}-contrato-de-compra-e-venda-assinado.pdf`,
    content_type: "application/pdf",
    size_bytes: 1_572_864,
    created_at: "2026-12-01T15:00:00Z",
    contact_id: bia.id,
    deal_id: name === "primeiro" ? deal.id : null,
  }));
  const row = (index: number) => ({ ...bia, id: index ? `cliente-${index}` : bia.id, name: index ? `Cliente ${index}` : longName });
  const rows = Array.from({ length: total }, (_, index) => row(index));
  page.on("request", (request) => addresses.push(request.url()));
  await page.route("**/api/**", async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const path = url.pathname.replace("/api/", "");
    const method = request.method();
    const list = (all: unknown[]) => {
      const current = Number(url.searchParams.get("page") ?? 1);
      const per_page = Number(url.searchParams.get("per_page") ?? 20);
      const data = all.slice((current - 1) * per_page, current * per_page);
      return route.fulfill({ json: { data, meta: { page: current, per_page, total: all.length } } });
    };
    if (path === "me") return route.fallback();
    if (path === "contacts" && method === "GET") return list(rows);
    if (path === "contacts" && method === "POST") return route.fulfill({ status: 201, json: { data: contact } });
    if (path === "contacts/matches") return route.fulfill({ json: { data: [] } });
    if (path === "contacts/searches") {
      searches.push(request.postDataJSON());
      return list([row(7)]);
    }
    if (path === `contacts/${bia.id}/timeline`) return list([]);
    if (path === `contacts/${bia.id}/consents`) return list(consents);
    if (path === `contacts/${bia.id}/reveals`) return route.fulfill({ json: { data: { value: "52998224725" } } });
    if (path === `contacts/${bia.id}`) {
      if (method === "PATCH") contact = { ...contact, ...request.postDataJSON(), version: contact.version + 1 };
      return route.fulfill({ json: { data: contact } });
    }
    if (path === "deals") return route.fulfill({ json: { data: [{ ...deal, contact_role: "buyer" }], meta: { page: 1, per_page: 20, total: 1 }, counts: dealCounts([deal]) } });
    if (path === `deals/${deal.id}`) return route.fulfill({ json: { data: deal } });
    if (path === "labels") return route.fulfill({ json: { data: [vip] } });
    if (path === "stages") return route.fulfill({ json: { data: [{ id: "visita", name: "Visita", kind: "open" }] } });
    if (path === "follow-ups" || path === "members") return list([]);
    if (path === "contact-documents") return route.fulfill({ json: { data: files } });
    if (path.startsWith("contact-documents/") && method === "DELETE") {
      const [data] = files.filter(({ id }) => path.endsWith(id));
      files = files.filter((file) => file !== data);
      return route.fulfill({ json: { data } });
    }
    return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } });
  });
  return { addresses, searches };
}

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
}

const record = `/clientes/${bia.id}`;
const region = (page: Page, name: string) => page.getByRole("region", { name, exact: true });

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the list and the new form have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await open(page, "/clientes", width, colorScheme);
      await expect(page.getByRole("link", { name: longName, exact: true })).toBeVisible();
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Novo cliente" }).click();
      const dialog = page.getByRole("dialog", { name: "Novo cliente" });
      await dialog.getByRole("button", { name: "Mais dados" }).click();
      await dialog.getByRole("button", { name: "Salvar" }).click();
      await expect(dialog.getByText("Informe o nome.")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`the record has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await open(page, record, width, colorScheme);
      await expect(region(page, "Negócios").getByText("Visita · Comprador")).toBeVisible();
      await expect(region(page, "Arquivos").getByText("1,5 MB").first()).toBeVisible();
      const profile = region(page, "Perfil e origem");
      await expect(profile.getByText("Autorização sem comprovante")).toBeVisible();
      await expect(profile.getByRole("link")).toHaveCount(0);
      await profile.getByRole("button", { name: "Carregar mais" }).click();
      await expect(profile.getByText(/^Autorização pelo site em 03\/12\/2026/)).toBeFocused();
      await expectAccessible(page, width);
      for (const section of ["Documentos pessoais", "Endereço", "Perfil e origem"]) {
        await page.getByRole("button", { name: `Editar ${section}` }).click();
        const dialog = page.getByRole("dialog", { name: `Editar ${section}` });
        await expect(dialog).toBeVisible();
        await expectAccessible(page, width);
        await dialog.getByRole("button", { name: "Cancelar" }).click();
        await expect(dialog).toBeHidden();
      }
    });

    test(`empty, failed and missing have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page, { total: 0 });
      await open(page, "/clientes", width, colorScheme);
      await expect(page.getByText("Nenhum cliente ainda")).toBeVisible();
      await expectAccessible(page, width);
      await page.goto("/clientes/nao-existe");
      await expect(page.getByRole("heading", { level: 1, name: "Não encontramos este cliente" })).toBeVisible();
      await expectAccessible(page, width);
      await page.route("**/api/contacts?*", (route) => route.fulfill({ status: 404, json: {} }));
      await page.goto("/clientes");
      await expect(page.getByText("Não foi possível carregar seus clientes.")).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

test("a CPF never reaches an address, and leaves with the page", async ({ page }) => {
  const { addresses, searches } = await serve(page);
  await open(page, "/clientes?busca=cliente", 1280);
  const search = page.getByRole("searchbox");
  await expect(search).toHaveValue("cliente");
  await search.fill("");
  await search.pressSequentially("529.982.247-25", { delay: 60 });
  await expect(page.getByText("1 cliente encontrado.")).toBeAttached();
  expect(searches).toContainEqual({ document: "529.982.247-25", page: 1, per_page: 20 });
  expect(page.url()).not.toMatch(/529|982|247/);
  expect(addresses.filter((address) => /529\D*982|982\D*247/.test(decodeURIComponent(address)))).toEqual([]);
});

test("a document typed slowly never goes in a GET, whole, wrong or beside a name", async ({ page }) => {
  test.slow();
  const { addresses, searches } = await serve(page);
  await open(page, "/clientes", 360);
  const search = page.getByRole("searchbox");
  for (const text of ["529.982.247-26", "Bia 529.982.247-25", "12ABC34501DE3"]) {
    await search.fill("");
    await search.pressSequentially(text, { delay: 400 });
    await expect(page.getByText("Digite o CPF ou CNPJ completo, sem outras palavras.")).toBeVisible();
  }
  expect(searches).toEqual([]);
  await search.fill("");
  await search.pressSequentially("529.982.247-25", { delay: 400 });
  await expect(page.getByText("1 cliente encontrado.")).toBeAttached();
  expect(searches).toEqual([{ document: "529.982.247-25", page: 1, per_page: 20 }]);
  const texts = addresses.map((address) => new URL(address).searchParams.get("text") ?? "");
  expect(texts.filter((text) => text.replace(/\D/g, "").length >= 9)).toEqual([]);
  expect(texts.filter((text) => /^[\da-z]{9,}$/i.test(text))).toEqual([]);
});

for (const width of [768, 1024, 1280]) {
  test(`the table fits at ${width}px`, async ({ page }) => {
    await serve(page);
    await open(page, "/clientes", width);
    const table = page.getByRole("table");
    await expect(table).toBeVisible();
    expect(await table.evaluate(({ scrollWidth, parentElement }) => scrollWidth - (parentElement?.clientWidth ?? 0))).toBeLessThanOrEqual(0);
  });
}

test("filters are in a sheet on the phone, and Back returns to the page before", async ({ page }) => {
  await serve(page);
  await open(page, "/clientes", 360);
  await page.getByRole("button", { name: "Filtros" }).press("Enter");
  const sheet = page.getByRole("dialog", { name: "Filtros" });
  await sheet.getByRole("combobox", { name: "Origem" }).selectOption("Lista da imobiliária");
  await expect(sheet.getByRole("combobox", { name: "Etiqueta" }).getByRole("option", { name: "VIP" })).toBeAttached();
  await sheet.getByRole("button", { name: "Ver resultados" }).press("Enter");
  await expect(page).toHaveURL("/clientes?origem=lista-da-imobiliaria");
  await expect(page.getByRole("button", { name: "Filtros (1)" })).toBeFocused();
  await page.getByRole("button", { name: /próxima/i }).press("Enter");
  await expect(page).toHaveURL(/pagina=2/);
  await expect(page.getByRole("heading", { name: "Lista de clientes" })).toBeFocused();
  await page.goBack();
  await expect(page).toHaveURL("/clientes?origem=lista-da-imobiliaria");
});

test("a customer is created by keyboard and the record takes the focus", async ({ page }) => {
  await serve(page);
  await open(page, "/clientes?novo=1", 360);
  const dialog = page.getByRole("dialog", { name: "Novo cliente" });
  await dialog.getByLabel("Nome").fill(longName);
  await dialog.getByLabel("WhatsApp").fill("62999990000");
  await dialog.getByLabel("WhatsApp").press("Enter");
  await expect(page).toHaveURL(record);
  await expect(page.getByRole("heading", { level: 1, name: longName })).toBeFocused();
  await expect(page.getByText("Cliente cadastrado.")).toBeVisible();
  await page.goBack();
  await expect(page).toHaveURL("/clientes");
  await expect(dialog).toBeHidden();
});

test("a section is edited, a number revealed and a file removed by keyboard", async ({ page }) => {
  await serve(page);
  await open(page, record, 360);
  await page.getByRole("combobox", { name: "Ir para" }).selectOption("Arquivos");
  await page.getByRole("button", { name: "Ir para a seção" }).press("Enter");
  await expect(page.getByRole("heading", { name: "Arquivos" })).toBeFocused();
  await page.getByRole("button", { name: /^Remover primeiro/ }).press("Enter");
  await page.getByRole("alertdialog").getByRole("button", { name: "Remover" }).press("Enter");
  await expect(region(page, "Arquivos").getByRole("listitem")).toHaveCount(1);
  await expect(region(page, "Arquivos").getByRole("listitem")).toBeFocused();

  await page.getByRole("button", { name: "Mostrar CPF" }).press("Enter");
  await expect(page.getByText("529.982.247-25")).toBeVisible();

  const edit = page.getByRole("button", { name: "Editar Sobre a pessoa" });
  await edit.press("Enter");
  await page.getByLabel("Profissão (opcional)").fill("Engenheira");
  await page.getByLabel("Profissão (opcional)").press("Enter");
  await expect(region(page, "Sobre a pessoa").getByText("Engenheira")).toBeVisible();
  await expect(edit).toBeFocused();
});

for (const isLarge of [false, true]) {
  test(`the notice of a conversation leads to the next follow-up at 320px${isLarge ? " with large text" : ""}`, async ({ page }) => {
    if (isLarge) await largeText(page);
    await serve(page);
    await page.route("**/api/activities", (route) => route.fulfill({ status: 201, json: { data: {} } }));
    await open(page, record, 320);
    const opener = page.getByRole("button", { name: "Registrar contato" });
    await opener.click();
    await page.getByRole("dialog", { name: "Registrar contato" }).getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Registro salvo.")).toBeVisible();
    const next = page.getByRole("button", { name: "Marcar follow-up" });
    await expectInReach(next);
    if (isLarge) await expectNothingLost(page);
    await next.press("Enter");
    const sheet = page.getByRole("dialog", { name: "Novo follow-up" });
    await expect(sheet.getByLabel("O que fazer?")).toBeFocused();
    await expect(sheet.getByText(longName)).toBeVisible();
    await expect(next).toHaveCount(0);
    await page.keyboard.press("Escape");
    await expect(sheet).toBeHidden();
    await expect(opener).toBeFocused();
  });
}

test("without the permission there is no way to a number or a file", async ({ page }) => {
  await serve(page);
  const permissions = ["customer:read", "customer:write"];
  await page.route("**/api/me", (route) =>
    route.fulfill({ json: { data: { ...owner, workspace: { ...owner.workspace, permissions } } } }),
  );
  const asked: string[] = [];
  page.on("request", (request) => asked.push(request.url()));
  await open(page, record, 1280);
  await expect(page.getByText("Você não tem acesso aos documentos.")).toBeVisible();
  await expect(region(page, "Negócios").getByText("Visita · Comprador")).toBeVisible();
  await expect(page.getByRole("button", { name: /Mostrar/ })).toHaveCount(0);
  await expect(region(page, "Arquivos")).toHaveCount(0);
  expect(asked.filter((url) => url.includes("contact-documents"))).toEqual([]);
});

for (const width of [360, 1280]) {
  test(`a sheet takes no second press while it leaves, and nor does the page behind it, at ${width}px`, async ({ page }) => {
    await serve(page);
    await open(page, record, width);
    await page.emulateMedia({ reducedMotion: "no-preference" });
    // It almost stands still until the end of the test. The dark layer leaves first, as it does without this.
    await page.addStyleTag({ content: "[data-slot=sheet-content][data-state=closed] { animation-duration: 60s !important; }" });
    const sent: string[] = [];
    page.on("request", (request) => {
      if (request.method() === "PATCH") sent.push(request.url());
    });
    const edit = page.getByRole("button", { name: "Editar Endereço" });
    await edit.click();
    const sheet = page.getByRole("dialog", { name: "Editar Endereço" });
    await sheet.getByLabel("Bairro").fill("Setor Inventado");
    const save = sheet.getByRole("button", { name: "Salvar" });
    // The sheet takes no press in its first half second, and the mouse, unlike a click on the button, does not wait for it.
    await expect(save).toBeEnabled();
    // Once it has stopped coming in: measured before that, the press falls outside the sheet, which asks whether to discard.
    await settled(page);
    const place = await save.boundingBox();
    if (!place) throw new Error("The button is not on the screen");
    const middle = [place.x + place.width / 2, place.y + place.height / 2] as const;
    await page.mouse.click(...middle);
    await expect(page.locator("[data-slot=sheet-content][data-state=closed]")).toBeVisible();
    await expect(page.locator("[data-slot=sheet-overlay]")).toHaveCount(0);
    await page.mouse.click(...middle);
    await page.keyboard.press("Enter");
    await page.locator("[data-slot=sheet-content][data-state=closed]").evaluate((leaving) => {
      for (const animation of leaving.getAnimations()) animation.finish();
    });
    await expect(sheet).toHaveCount(0);
    await expect(edit).toBeFocused();
    expect(sent).toHaveLength(1);
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(page).toHaveURL(new RegExp(`${record}$`));
  });
}

test("an error under a focused field stays clear of the sheet footer at 360x800", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/clientes?novo=1");
  const sheet = page.getByRole("dialog", { name: "Novo cliente" });
  await sheet.getByRole("button", { name: "Mais dados" }).press("Enter");
  const email = sheet.getByLabel("E-mail", { exact: false }).first();
  await email.fill("x");
  await sheet.getByRole("button", { name: "Salvar" }).press("Enter");
  await expect(email).toHaveAttribute("aria-invalid", "true");
  await sheet.locator(".overflow-y-auto").evaluate((element) => element.scrollTo(0, 0));
  await email.focus();
  const ids = ((await email.getAttribute("aria-describedby")) ?? "").split(" ");
  const lastLine = await sheet.locator(`[id="${ids.at(-1)}"]`).boundingBox();
  const footer = await sheet.getByRole("button", { name: "Cancelar" }).locator("..").boundingBox();
  expect((footer?.y ?? 0) - ((lastLine?.y ?? 0) + (lastLine?.height ?? 0))).toBeGreaterThanOrEqual(24);
});

const arrived = {
  arrived_at: "2026-12-23T15:00:00Z",
  told_at: null as string | null,
  reviewed_at: null as string | null,
  changes: [
    { block: "name", changed_on: "2026-12-10" },
    { block: "address", changed_on: "2026-12-11" },
  ],
  same_document_as: { id: "outra", name: "Outra Pessoa Inventada ".repeat(5).trim() },
  may_be_repeated: true,
  missing_files: [`${"contrato-assinado-".repeat(6)}.pdf`],
  missing_files_count: 1,
  documents_waited_until: "2026-12-20",
  files_may_name_others: true,
};

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`who arrived from an agency, from Início to the last step, at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page, { total: 1 });
      let arrival = arrived;
      await page.route("**/api/contacts/*/arrival", (route) => route.fulfill({ json: { data: arrival } }));
      await page.route("**/api/contacts/*/arrival/*", (route) => {
        const step = route.request().url().endsWith("told") ? "told_at" : "reviewed_at";
        arrival = { ...arrival, [step]: "2026-12-24T15:00:00Z" };
        return route.fulfill({ status: 204 });
      });
      await open(page, "/", width, colorScheme);
      const block = region(page, "Clientes que chegaram (1)");
      await expect(block).toBeVisible();
      await expectAccessible(page, width);
      await block.getByRole("link", { name: "Ver clientes" }).click();
      await expect(page).toHaveURL(/\/clientes\?chegada=pendentes$/);
      await expect(page.getByText("Chegou agora").filter({ visible: true })).toHaveCount(1);
      await expectAccessible(page, width);
      await page.getByRole("link", { name: longName, exact: true }).click();

      const card = region(page, "Este cliente chegou de uma imobiliária");
      await expect(card.getByRole("link", { name: /^Escrever no WhatsApp/ })).toHaveAttribute(
        "href",
        /^https:\/\/wa\.me\/5562999990000\?text=Ol%C3%A1%2C%20Bia!/,
      );
      await expect(card.getByRole("button", { name: /^Unir com/ })).toBeVisible();
      await expectAccessible(page, width);
      await card.getByRole("button", { name: "Conferir a base legal" }).click();
      await expect(page.getByRole("heading", { name: "Perfil e origem" })).toBeFocused();
      await card.getByRole("button", { name: "Já avisei" }).click();
      await expect(card.getByText("Avisado em 24/12/2026.")).toBeFocused();
      await card.getByRole("button", { name: "Já conferi" }).click();
      await expect(card.getByRole("heading")).toBeFocused();
      await expect(card.getByRole("button")).toHaveCount(0);
      await expectAccessible(page, width);
      await page.getByRole("main").getByRole("link", { name: "Clientes", exact: true }).click();
      await expect(page).toHaveURL(/\/clientes\?chegada=pendentes$/);
    });
  }
}

test("Conferir goes to the record on the screen, with another one opened before", async ({ page }) => {
  await serve(page, { total: 2 });
  const other = { ...bia, id: "cliente-1", name: "Cliente 1" };
  await page.route("**/api/contacts/cliente-1", (route) => route.fulfill({ json: { data: other } }));
  await page.route("**/api/contacts/cliente-1/{timeline,consents}*", (route) =>
    route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 } } }),
  );
  await page.route("**/api/contacts/*/arrival", (route) =>
    route.fulfill({ json: { data: route.request().url().includes(bia.id) ? arrived : null } }),
  );
  await open(page, "/clientes", 1280);
  await page.getByRole("link", { name: "Cliente 1", exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Cliente 1" })).toBeVisible();
  await page.getByRole("main").getByRole("link", { name: "Clientes", exact: true }).click();
  await page.getByRole("link", { name: longName, exact: true }).click();
  const card = region(page, "Este cliente chegou de uma imobiliária");
  await card.getByRole("button", { name: "Conferir a base legal" }).click();
  await expect(page.getByRole("heading", { name: "Perfil e origem" })).toBeFocused();
  await expect(page).toHaveURL(new RegExp(`${record}$`));
  await page.goBack();
  await expect(page).toHaveURL(/\/clientes$/);
});

test("the card of who arrived fits in 320px", async ({ page }) => {
  await serve(page);
  await page.route("**/api/contacts/*/arrival", (route) => route.fulfill({ json: { data: arrived } }));
  await open(page, record, 320);
  await expect(region(page, "Este cliente chegou de uma imobiliária")).toBeVisible();
  await expectAccessible(page, 320);
});

const caio = { id: "0193e0a0-0000-7000-8000-0000000000b7", name: "Caio Inventado de Sobrenome Bastante Comprido" };

async function serveReferrals(page: Page) {
  await serve(page);
  let details: Schemas["ReferralDetailsDto"] | undefined;
  const sent: unknown[] = [];
  const person = { ...bia, ...caio, email: null, labels: [] };
  const meta = { page: 1, per_page: 20, total: 1 };
  const save = (change: Partial<Schemas["ReferralDetailsDto"]>) => {
    details = {
      version: 1,
      state: "in_progress",
      referrer: caio,
      note: null,
      invalid_reason: null,
      recorded_at: "2026-12-10T13:30:00Z",
      recorded_by: "Ana Exemplo",
      registered_on: "2026-12-01",
      is_old: true,
      ...details,
      ...change,
    };
  };
  await page.route(`**/api/contacts/${bia.id}`, (route) => route.fulfill({ json: { data: { ...bia, has_referrals: true } } }));
  await page.route("**/api/contacts?*", (route) => route.fulfill({ json: { data: [person], meta, has_referrals: true } }));
  await page.route(`**/api/contacts/${bia.id}/referrals-made**`, (route) => {
    const made = { contact_id: caio.id, name: caio.name, recorded_at: "2026-11-20T15:00:00Z", state: "succeeded" };
    return route.fulfill({ json: { data: [made], succeeded: 1, meta } });
  });
  await page.route(`**/api/contacts/${bia.id}/referral{,/**}`, (route) => {
    const request = route.request();
    if (request.method() === "GET") return route.fulfill({ json: { data: details ? { details } : null } });
    const body = request.postDataJSON();
    sent.push(body);
    if (request.url().endsWith("/remove")) details = undefined;
    else if (request.url().endsWith("/validity")) save({ version: 2, state: "invalid", invalid_reason: body.reason });
    else save({ note: body.note });
    return route.fulfill({ status: 204 });
  });
  return sent;
}

for (const width of [320, 360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`who referred is registered, marked and removed by keyboard at ${width}px ${colorScheme}`, async ({ page }) => {
      const sent = await serveReferrals(page);
      await open(page, record, width, colorScheme);
      const block = region(page, "Indicado por");
      await block.getByRole("button", { name: "Registrar quem indicou" }).press("Enter");
      const form = page.getByRole("dialog", { name: "Indicado por" });
      await form.getByRole("searchbox").fill("Caio");
      await form.getByRole("button", { name: new RegExp(caio.name) }).press("Enter");
      const note = form.getByLabel("Observação (opcional)");
      await expect(note).toBeFocused();
      await note.fill("Vizinho dela.");
      await expectAccessible(page, width);
      await form.getByRole("button", { name: "Salvar" }).press("Enter");
      await expect(form).toBeHidden();
      await expect(block.getByRole("link", { name: caio.name })).toBeVisible();
      await expect(block.getByText("Este cliente já estava cadastrado em 01/12/2026.")).toBeVisible();
      await expect(region(page, "Indicações feitas").getByText("1 indicação · 1 deu certo").last()).toBeVisible();
      await expect(block.getByRole("heading", { name: "Indicado por" })).toBeFocused();
      await expectAccessible(page, width);

      const mark = block.getByRole("button", { name: "Marcar como não válida" });
      await mark.press("Enter");
      const invalid = page.getByRole("dialog", { name: "Marcar como não válida" });
      await invalid.getByLabel("Motivo").fill("Já era cliente.");
      await expectAccessible(page, width);
      await invalid.getByRole("button", { name: "Marcar como não válida" }).press("Enter");
      await expect(invalid).toBeHidden();
      await expect(block.getByText("Já era cliente.")).toBeVisible();

      await block.getByRole("button", { name: "Remover indicação" }).press("Enter");
      const remove = page.getByRole("dialog", { name: "Remover indicação" });
      await remove.getByRole("button", { name: "Remover indicação" }).press("Enter");
      await expect(remove.getByText("Conte o motivo.")).toBeVisible();
      await expect(remove.getByLabel("Motivo")).toBeFocused();
      await expectAccessible(page, width);
      await page.keyboard.type("Engano.");
      await remove.getByRole("button", { name: "Remover indicação" }).press("Enter");
      await expect(remove).toBeHidden();
      await expect(block.getByRole("button", { name: "Registrar quem indicou" })).toBeVisible();
      expect(sent).toEqual([
        { referrer_id: caio.id, note: "Vizinho dela.", reason: null },
        { version: 1, is_valid: false, reason: "Já era cliente." },
        { version: 2, reason: "Engano." },
      ]);
    });
  }

  test(`who referred someone is a filter of the list at ${width}px`, async ({ page }) => {
    await serveReferrals(page);
    await open(page, "/clientes", width);
    if (width < 1024) await page.getByRole("button", { name: "Filtros" }).press("Enter");
    const filter = page.getByRole("combobox", { name: "Indicações" }).filter({ visible: true });
    const asked = page.waitForRequest(/referrals=made/);
    await filter.selectOption("Quem indicou alguém");
    await asked;
    await expect(page).toHaveURL("/clientes?indicou=1");
    await expectAccessible(page, width);
  });
}

test("who referred fits at 320px with large text", async ({ page }) => {
  await largeText(page);
  await serveReferrals(page);
  await open(page, record, 320);
  await region(page, "Indicado por").getByRole("button", { name: "Registrar quem indicou" }).click();
  const form = page.getByRole("dialog", { name: "Indicado por" });
  await form.getByRole("searchbox").fill("Caio");
  await form.getByRole("button", { name: new RegExp(caio.name) }).click();
  const save = form.getByRole("button", { name: "Salvar" });
  await expectNothingLost(page, save);
  await save.click();
  await expect(form).toBeHidden();
  await expectNothingLost(page);
});
