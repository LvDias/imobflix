import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { dealCounts } from "./deal-counts";
import { expectAccessible } from "./axe";
import { expectNothingLost, largeText } from "./large-text";
import { openAll, openRecordRows } from "./record-rows";
import { expect, owner, test } from "./test";

test.beforeEach(({ context }) => openRecordRows(context));

type Schemas = components["schemas"];

const longName = "Bia Inventada de Sobrenome Bastante Comprido Para Caber";
const longTitle = "Apartamento de 3 quartos no Residencial Inventado, com título bem comprido para caber em duas linhas";
const at = "2026-12-20T15:00:00Z";
const meta = (total: number) => ({ page: 1, per_page: 20, total });

const flat: Schemas["PropertyDto"] = {
  id: "imovel",
  version: 1,
  code: "IM-0042",
  status: "available",
  title: longTitle,
  title_is_manual: true,
  automatic_title: "Apartamento, Centro",
  purpose: "sale",
  category: "apartment",
  state: "GO",
  city: "Goiânia",
  district: "Centro",
  sale_price_cents: 65_000_000,
  total_area_unit: "square_meter",
  guarantees: [],
  reference_points: [],
  missing: [],
  can_manage: true,
  has_price_history: false,
  created_at: at,
  updated_at: at,
};
const rented = { ...flat, id: "locacao", code: "IM-0043", title: "Sala para alugar", purpose: "rent", sale_price_cents: null, rent_cents: 250_000 };
const party = (contact_id: string, name: string, role: Schemas["PartyRoleDto"], is_main = false) => ({
  contact_id,
  name,
  role,
  is_main,
  whatsapp: "+5562999990000",
});
const start: Schemas["DealDto"] = {
  id: "negocio",
  version: 1,
  stage_id: "visita",
  property_title: "Ap Bueno 3q",
  value_cents: 63_000_000,
  fee: { typed: "amount_cents", amount_cents: 910_000, percentage: "1.4000" },
  assignees: [{ id: "ana", name: "Ana Exemplo" }],
  labels: [],
  is_link_unavailable: false,
  leads: [],
  erasure_request_ids: [],
  missing: { deal: [], contacts: [] },
  parties: [party("bia", longName, "buyer", true)],
  is_late: false,
  possible_duplicate: false,
  created_at: at,
  updated_at: at,
};
const stages = [
  { id: "visita", name: "Visita", kind: "open" },
  { id: "fechado", name: "Fechado", kind: "closed" },
  { id: "perdido", name: "Perdido", kind: "lost" },
];

const rui: Schemas["PropertyOwnerDto"] = { contact_id: "rui", name: "Rui Inventado", whatsapp: "+5562999990000", is_removed: false };
// Of a customer that the captor does not open: a reference comes in place of the id.
const unseen: Schemas["PropertyOwnerDto"] = {
  contact_id: null,
  reference: "0190a1b2-0000-8000-8000-000000000001",
  name: "Lia Inventada de Sobrenome Bastante Comprido Para Caber",
  whatsapp: "+5562999991111",
  is_removed: false,
};
const captorOf: Schemas["PropertyListingDto"] = {
  belongs_to: "agency",
  captor: { name: "Ana Exemplo" },
  is_captor: true,
  sees_everything: true,
  can_edit: true,
  can_change_captor: false,
};

const interestIn = (property_of_interest: string): Schemas["LeadDto"] => ({
  id: "interesse",
  version: 1,
  contact_id: "bia",
  deal_id: "negocio",
  intent: "buy",
  source: "site",
  property_of_interest,
  received_at: at,
});

async function serve(page: Page, { linked = false, closed = 0, enabled = true, owners = [rui], inAgency = false, listing = captorOf, unavailable = false, purpose = flat.purpose, interest = "" } = {}) {
  let property = { ...flat, purpose, ...(inAgency && { listing }) };
  let deal: Schemas["DealDto"] = start;
  const captor_follows = "following_captor_id" in listing ? listing.captor?.name : null;
  const link = (lacks: boolean) => ({
    id: flat.id,
    code: flat.code,
    is_removed: false,
    // Null, as the server answers, to who does not see the owners.
    lacks_owner_in_deal: listing.sees_everything ? lacks : null,
    ...(inAgency && { captor_follows }),
  });
  if (linked) deal = { ...deal, property_title: flat.title, linked_property: link(true) };
  if (interest) deal = { ...deal, leads: [interestIn(interest)] };
  if (unavailable) deal = { ...deal, property_title: flat.title, is_link_unavailable: true };
  const cards = Array.from({ length: 6 }, (_, index) => ({
    id: `negocio-${index}`,
    version: 1,
    stage_id: index < closed ? "fechado" : "visita",
    customer: { contact_id: `c-${index}`, name: index === 5 ? longName : `Cliente ${index}` },
    property_title: flat.title,
    value_cents: 99_999_999_999,
    labels: [],
    assignees: [{ id: "ana", name: "Ana Exemplo de Nome Comprido" }],
    checklist: { done: 0, total: 0 },
    closed_on: index < closed ? "2026-12-20" : null,
    is_late: false,
    possible_duplicate: false,
    updated_at: at,
  }));
  const permissions = [...(owner.workspace?.permissions ?? []), "property:read", "property:write", "property:manage"];
  const user = { ...owner, properties_enabled: enabled, can_register_properties: enabled, workspace: { ...owner.workspace, permissions } };
  if (inAgency) {
    const workspace = { ...user.workspace, id: owner.workspace!.id, role: "broker" as const };
    const isOfBroker = (permission: string) => !["customer:manage", "property:manage"].includes(permission);
    Object.assign(user, {
      workspaces: [{ id: workspace.id, name: "Imobiliária Exemplo", kind: "agency", role: "broker" }],
      workspace: { ...workspace, permissions: permissions.filter(isOfBroker) },
    });
  }
  await page.route("**/api/**", async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const path = url.pathname.replace("/api/", "");
    const method = request.method();
    const reply = (data: unknown, status = 200) => route.fulfill({ status, json: { data } });
    const list = (data: unknown[]) => route.fulfill({ json: { data, meta: meta(data.length) } });
    if (path === "me") return reply(user);
    if (path === "deals/negocio") {
      if (method === "PATCH") {
        const { parties, property_id } = request.postDataJSON();
        deal = { ...deal, version: deal.version + 1 };
        if (parties) {
          deal.parties = parties.map(({ contact_id, role }: Schemas["DealPartyBody"]) =>
            party(contact_id, contact_id === "bia" ? longName : "Rui Inventado", role, contact_id === "bia"),
          );
        }
        const lacks = !deal.parties.some(({ contact_id }) => contact_id === "rui");
        if (property_id) deal = { ...deal, property_title: flat.title };
        if (property_id === null) deal = { ...deal, linked_property: null, is_link_unavailable: false };
        else if (property_id || deal.linked_property) {
          deal = { ...deal, linked_property: link(lacks), is_link_unavailable: false };
        }
      }
      return reply(deal);
    }
    if (path === "deals/negocio/close") return reply({ id: deal.id, version: 9, stage_id: "fechado" });
    if (path === "deals" && method === "POST") return reply({ id: "negocio", version: 1, stage_id: "visita" }, 201);
    if (path === "deals") {
      const rows = url.searchParams.get("property_id") ? cards : [];
      const [current, per_page] = [Number(url.searchParams.get("page") ?? 1), Number(url.searchParams.get("per_page") ?? 20)];
      const data = rows.slice((current - 1) * per_page, current * per_page);
      return route.fulfill({ json: { data, meta: { page: current, per_page, total: rows.length }, counts: dealCounts(rows) } });
    }
    if (path === "deals/negocio/checklist") return reply([]);
    if (path === "properties") return list(url.searchParams.get("status") === "all" ? [property, rented] : [property]);
    const isHidden = inAgency && !listing.sees_everything && /^properties\/imovel(?!\/overview)/.test(path);
    if (isHidden) return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } });
    if (path === "properties/imovel" || (inAgency && path === "properties/imovel/overview")) return reply(property);
    if (path === "properties/imovel/status") {
      property = { ...property, status: request.postDataJSON().status, version: property.version + 1 };
      return reply(property);
    }
    if (path === "properties/imovel/owners") {
      return reply({ property_version: 1, owners });
    }
    if (path === "properties/imovel/registry-number") return reply({ property_version: 1, masked: null });
    if (path === "properties/imovel/rentals") return route.fulfill({ json: { data: [], meta: meta(0), can_register: true } });
    if (path === "properties/imovel/rentals/situation") return reply({ is_rented: false });
    if (path === "stages") return reply(stages);
    if (path === "contacts") return list([{ id: "bia", name: longName, whatsapp: "+5562999990000", profiles: [] }]);
    if (["labels", "contact-documents"].includes(path)) return reply([]);
    if (path.startsWith("finance")) return route.fallback();
    if (["follow-ups", "members"].includes(path) || /\/(timeline|history)$/.test(path)) return list([]);
    return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } });
  });
}

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
}

const region = (page: Page, name: string) => page.getByRole("region", { name, exact: true });
const button = (page: Page, name: string | RegExp) => page.getByRole("button", { name, exact: true });

for (const width of [360, 768, 1024, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`linking a deal to a property has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await open(page, "/negocios/negocio", width, colorScheme);
      await button(page, "Ligar a um imóvel").press("Enter");
      const sheet = page.getByRole("dialog", { name: "Ligar a um imóvel" });
      await sheet.getByRole("searchbox").fill("ap");
      await expect(sheet.getByText("Só para locação. Registre a locação na ficha do imóvel.")).toBeVisible();
      await expectAccessible(page, width);
      await sheet.getByRole("button", { name: /IM-0042/ }).press("Enter");
      await expect(sheet.getByRole("heading", { name: "O que muda no negócio" })).toBeFocused();
      await expect(sheet.getByRole("checkbox", { name: "Rui Inventado" })).toBeVisible();
      await expectAccessible(page, width);
      await sheet.getByRole("button", { name: "Ligar imóvel" }).press("Enter");
      await expect(page.getByText("Imóvel ligado ao negócio.")).toBeVisible();
      await expect(region(page, "Imóvel e valores").getByRole("link", { name: longTitle })).toBeVisible();
      await expect(button(page, "Incluir proprietário")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`closing without the owner has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page, { linked: true });
      await open(page, "/negocios/negocio", width, colorScheme);
      await openClosing(page);
      await expect(page.getByText("Rui Inventado, proprietário do imóvel, não está neste negócio.")).toBeVisible();
      await expect(page.getByRole("dialog").getByRole("button", { name: "Incluir proprietário" })).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`the deals of a property have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page, { closed: 1 });
      await open(page, "/imoveis/imovel", width, colorScheme);
      // It is above the rows.
      await expect(button(page, "Marcar como vendido")).toBeVisible();
      await openAll(page);
      const deals = region(page, "Negócios");
      await expect(deals.getByRole("listitem")).toHaveCount(5);
      await deals.getByRole("button", { name: "Ver todos (6)" }).press("Enter");
      await expect(deals.getByRole("listitem").last()).toBeFocused();
      await expectAccessible(page, width);
      await button(page, "Criar negócio").press("Enter");
      const sheet = page.getByRole("dialog", { name: "Novo negócio" });
      await expect(sheet.getByLabel("Valor em reais (opcional)")).toHaveValue("650.000,00");
      await expectAccessible(page, width);
    });
  }
}

async function openClosing(page: Page) {
  await button(page, /^Fechar negócio/).first().press("Enter");
}

test("by keyboard, the owner enters before closing, and the closing leads to the property", async ({ page }) => {
  await serve(page, { linked: true, closed: 1 });
  await open(page, "/negocios/negocio", 360);
  await openClosing(page);
  const sheet = page.getByRole("dialog");
  await sheet.getByRole("button", { name: "Incluir proprietário" }).press("Enter");
  await expect(sheet.getByText("não está neste negócio.")).toHaveCount(0);
  await expect(sheet.getByRole("button", { name: "Fechar negócio" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByText(/^Negócio fechado\./)).toBeVisible();
  // The sheet gives the focus back as it leaves: Enter before that would open it again.
  await expect(sheet).toHaveCount(0);
  await expect(button(page, /^Fechar negócio/).first()).toBeFocused();
  await button(page, "Ver imóvel").press("Enter");
  await expect(page).toHaveURL("/imoveis/imovel");
  await button(page, "Marcar como vendido").press("Enter");
  await expect(page.getByText("Situação alterada para Vendido.")).toBeVisible();
  await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
  await expect(page.getByText("Este imóvel tem um negócio fechado.")).toHaveCount(0);
});

for (const width of [320, 1280]) {
  test(`a captor who opens the record of no owner is told who may include one, at ${width}px`, async ({ page }) => {
    await serve(page, { linked: true, inAgency: true, owners: [unseen] });
    const ownersRead = page.waitForResponse("**/api/properties/imovel/owners");
    await open(page, "/negocios/negocio", width);
    await expect(region(page, "Imóvel e valores").getByRole("link", { name: longTitle })).toBeVisible();
    await openClosing(page);
    await ownersRead;
    const sheet = page.getByRole("dialog");
    await expect(sheet).toContainText("O proprietário do imóvel não está neste negócio.");
    await expect(sheet).toContainText("Peça ao titular ou a um administrador para incluir.");
    await expect(sheet).not.toContainText("inclua antes de fechar");
    // Neither in the closing nor in the deal behind it: it would open a sheet with nobody to choose.
    await expect(page.getByRole("button", { name: "Incluir proprietário", includeHidden: true })).toHaveCount(0);
    await expectAccessible(page, width);
    // It is only a notice.
    await sheet.getByRole("button", { name: "Fechar negócio" }).press("Enter");
    await expect(page.getByText(/^Negócio fechado\./)).toBeVisible();
  });
}

test("a captor who opens the record of one of the owners includes that one", async ({ page }) => {
  await serve(page, { linked: true, inAgency: true, owners: [unseen, rui] });
  await open(page, "/negocios/negocio", 320);
  await openClosing(page);
  const sheet = page.getByRole("dialog");
  const saved = page.waitForRequest((request) => request.method() === "PATCH");
  await sheet.getByRole("button", { name: "Incluir proprietário" }).press("Enter");
  expect((await saved).postDataJSON().parties).toEqual([
    { contact_id: "bia", role: "buyer" },
    { contact_id: "rui", role: "seller" },
  ]);
  await expect(sheet.getByText("não está neste negócio.")).toHaveCount(0);
  await expect(sheet.getByRole("button", { name: "Fechar negócio" })).toBeFocused();
});

for (const width of [320, 1280]) {
  test(`a colleague of the captor sells the property without its owner, at ${width}px`, async ({ page }) => {
    const listing = { ...captorOf, captor: { name: longName }, is_captor: false, sees_everything: false, can_edit: false, following_captor_id: "captador" };
    await serve(page, { inAgency: true, listing });
    const asked: string[] = [];
    page.on("request", (request) => asked.push(new URL(request.url()).pathname));
    await open(page, "/imoveis/imovel", width);
    await openAll(page);
    await expect(region(page, "Negócios").getByRole("link").first()).toBeVisible();
    await expect(page.getByRole("button", { name: "Criar negócio" })).toBeVisible();
    await expectAccessible(page, width);

    await button(page, "Criar negócio").press("Enter");
    await expect(page.getByRole("dialog", { name: "Novo negócio" })).toContainText(`${longName} vai acompanhar este negócio:`);
    await expectAccessible(page, width);

    await page.goto("/negocios/negocio");
    await button(page, "Ligar a um imóvel").press("Enter");
    const sheet = page.getByRole("dialog", { name: "Ligar a um imóvel" });
    await sheet.getByRole("searchbox").fill("ap");
    await sheet.getByRole("button", { name: new RegExp(`^${longTitle}`) }).press("Enter");
    await expect(sheet).toContainText("Confira com quem capta o imóvel se o proprietário precisa entrar neste negócio.");
    await expect(sheet).toContainText(`${longName} vai acompanhar este negócio:`);
    await expectAccessible(page, width);
    await sheet.getByRole("button", { name: "Ligar imóvel" }).press("Enter");
    await expect(page.getByText("Imóvel ligado ao negócio.")).toBeVisible();
    await expect(page.getByText(`${longName} pode acompanhar a etapa deste negócio.`)).toBeVisible();
    await expectAccessible(page, width);
    expect(asked).not.toContain("/api/properties/imovel/owners");
  });
}

for (const width of [320, 1280]) {
  test(`a deal says only that its property is not available any more, and changes it, at ${width}px`, async ({ page }) => {
    await serve(page, { inAgency: true, unavailable: true });
    await open(page, "/negocios/negocio", width);
    const section = region(page, "Imóvel e valores");
    const notice = section.getByText("O imóvel ligado não está mais disponível para você. Os dados do negócio continuam.");
    await expect(notice).toBeVisible();
    await expect(section).toContainText("Enquanto o link existir, quem capta o imóvel pode acompanhar a etapa deste negócio.");
    await expect(section).toContainText(longTitle);
    await expect(section.getByRole("link")).toHaveCount(0);
    await expect(section).not.toContainText("IM-0042");
    await expectAccessible(page, width);

    await button(page, "Trocar o imóvel ligado").press("Enter");
    const sheet = page.getByRole("dialog", { name: "Ligar a um imóvel" });
    await sheet.getByRole("searchbox").fill("ap");
    await sheet.getByRole("button", { name: /IM-0042/ }).press("Enter");
    await sheet.getByRole("button", { name: "Ligar imóvel" }).press("Enter");
    await expect(section.getByRole("link", { name: longTitle })).toBeVisible();
    await expect(notice).toHaveCount(0);
  });
}

test("a deal is created from the property and opens", async ({ page }) => {
  await serve(page);
  await open(page, "/imoveis/imovel", 1280);
  await button(page, "Criar negócio").press("Enter");
  const sheet = page.getByRole("dialog", { name: "Novo negócio" });
  await sheet.getByRole("searchbox").fill("bia");
  await sheet.getByRole("button", { name: /^Bia Inventada/ }).press("Enter");
  await expect(sheet.getByRole("radio", { name: "Comprar" })).toBeFocused();
  await expect(sheet.getByRole("radio", { checked: true })).toHaveCount(0);
  await page.keyboard.press("Space");
  await sheet.getByLabel("Valor em reais (opcional)").press("Enter");
  await expect(page).toHaveURL("/negocios/negocio");
  await expect(page.getByRole("heading", { level: 1 })).toContainText("Bia Inventada");
});

for (const isLarge of [false, true]) {
  test(`a rental finds its way from Negócios and from a visit, at 320px ${isLarge ? "with the text at 200%" : "with the common text"}`, async ({ page }) => {
    if (isLarge) await largeText(page);
    const check = () => (isLarge ? expectNothingLost(page) : expectAccessible(page, 320));
    const sheet = page.getByRole("dialog");
    await serve(page, { closed: 1, purpose: "sale_and_rent" });
    await open(page, "/imoveis/imovel", 320);
    await expect(page.getByText("Este imóvel tem um negócio fechado. Se foi uma venda, marque como vendido.")).toBeVisible();
    await check();
    await button(page, "Criar negócio").press("Enter");
    await expect(sheet.getByText("Para alugar, marque follow-ups no cliente e, ao fechar, registre a locação na ficha do imóvel.")).toBeVisible();
    await check();

    await open(page, "/negocios/negocio", 320);
    await button(page, "Ligar a um imóvel").press("Enter");
    await sheet.getByRole("searchbox").fill("ap");
    await expect(sheet.getByText("Só para locação. Registre a locação na ficha do imóvel.")).toBeVisible();
    await check();

    await open(page, "/agenda", 320);
    await button(page, "Novo follow-up").first().press("Enter");
    await expect(sheet.getByText("Em uma visita, escreva qual é o imóvel.")).toBeVisible();
    await check();
  });
}

const fromInterest = "Ligar imóvel do interesse recebido em 20/12/2026 12:00";

for (const width of [320, 360, 1280]) {
  test(`by keyboard, the text of the interest opens the search, and the person chooses, at ${width}px`, async ({ page }) => {
    await serve(page, { interest: "Apartamento de 3 quartos no Residencial Inventado" });
    const asked: (string | null)[] = [];
    const changes: unknown[] = [];
    page.on("request", (request) => {
      const { pathname, searchParams } = new URL(request.url());
      if (pathname === "/api/properties") asked.push(searchParams.get("text"));
      if (request.method() === "PATCH") changes.push(request.postDataJSON());
    });
    await open(page, "/negocios/negocio", width);
    const link = region(page, "Dados do interesse").getByRole("button", { name: fromInterest, exact: true });
    await expect(link).toBeVisible();
    expect((await link.boundingBox())!.height).toBeGreaterThanOrEqual(width < 768 ? 44 : 36);
    await expectAccessible(page, width);

    await link.press("Enter");
    const sheet = page.getByRole("dialog", { name: "Ligar a um imóvel" });
    await expect(sheet.getByRole("searchbox")).toBeFocused();
    await expect(sheet.getByRole("searchbox")).toHaveValue("Apartamento de 3 quartos no Residencial Inventado");
    await expect(sheet.getByText("2 imóveis encontrados.")).toBeVisible();
    expect(new Set(asked)).toEqual(new Set(["Apartamento de 3 quartos no Residencial Inventado"]));
    await expectAccessible(page, width);
    await page.keyboard.press("Escape");
    await expect(sheet).toHaveCount(0);
    await expect(link).toBeFocused();
    expect(changes).toEqual([]);

    await page.keyboard.press("Enter");
    await sheet.getByRole("button", { name: /IM-0042/ }).press("Enter");
    await sheet.getByRole("button", { name: "Ligar imóvel" }).press("Enter");
    await expect(page.getByText("Imóvel ligado ao negócio.")).toBeVisible();
    await expect(page.getByRole("heading", { name: "Imóvel e valores" })).toBeFocused();
    await expect(region(page, "Imóvel e valores").getByRole("link", { name: longTitle })).toBeVisible();
    await expect(link).toHaveCount(0);
    expect(changes).toEqual([{ version: 1, property_id: "imovel" }]);
    await expectAccessible(page, width);
  });

  test(`the personal data in the text of the interest goes to no address, at ${width}px`, async ({ page }) => {
    const written = "Residencial Inventado, CPF 529.982.247-25, WhatsApp (62) 99999-0000 e bia@exemplo.com";
    await serve(page, { interest: written });
    const asked: string[] = [];
    page.on("request", (request) => asked.push(decodeURIComponent(request.url())));
    page.on("framenavigated", (frame) => asked.push(decodeURIComponent(frame.url())));
    await open(page, "/negocios/negocio", width);
    await button(page, fromInterest).press("Enter");
    const sheet = page.getByRole("dialog", { name: "Ligar a um imóvel" });
    await expect(sheet.getByRole("searchbox")).toHaveValue("Residencial Inventado");
    await expect(sheet.getByText("2 imóveis encontrados.")).toBeVisible();
    await expect(page).toHaveURL("/negocios/negocio");
    expect(asked.some((url) => url.includes("/api/properties?text=Residencial"))).toBe(true);
    expect(asked.filter((url) => /529|247|99999|0000|exemplo\.com|CPF|WhatsApp/.test(url))).toEqual([]);
    await expectAccessible(page, width);
    await page.keyboard.press("Escape");
    await expect(sheet).toHaveCount(0);
    await expect(region(page, "Dados do interesse")).toContainText(written);
  });
}

test("taking the property away asks first, and leaves the text", async ({ page }) => {
  await serve(page, { linked: true });
  await open(page, "/negocios/negocio", 360);
  await button(page, "Desligar o imóvel").press("Enter");
  const dialog = page.getByRole("alertdialog", { name: "Desligar este imóvel?" });
  await dialog.getByRole("button", { name: "Desligar" }).press("Enter");
  await expect(page.getByText("Imóvel desligado.")).toBeVisible();
  await expect(button(page, "Ligar a um imóvel")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Imóvel e valores" })).toBeFocused();
});

test("with properties turned off, the deal is the one of today and asks nothing of a property", async ({ page }) => {
  const asked: string[] = [];
  page.on("request", (request) => {
    const { pathname, search } = new URL(request.url());
    if (pathname.startsWith("/api/") && /propert/.test(pathname + search)) asked.push(pathname + search);
  });
  await serve(page, { linked: true, enabled: false, interest: longTitle });
  await open(page, "/negocios/negocio", 360);
  const typed = region(page, "Imóvel e valores");
  await expect(typed).toContainText(longTitle);
  await expect(region(page, "Participantes")).toContainText(longName);
  const nothingNew = async () => {
    await expect(page.getByText(/Imóvel cadastrado|Estes dados são do negócio|IM-0042|proprietári/)).toHaveCount(0);
    await expect(page.getByRole("button", { name: /Ligar a um imóvel|Ligar imóvel|o imóvel ligado|Desligar|Incluir propriet/ })).toHaveCount(0);
    await expect(page.locator('a[href^="/imoveis"]')).toHaveCount(0);
  };
  await nothingNew();
  await openClosing(page);
  const sheet = page.getByRole("dialog");
  await expect(sheet.getByRole("button", { name: "Fechar negócio" })).toBeVisible();
  await nothingNew();
  await sheet.getByRole("button", { name: "Fechar negócio" }).press("Enter");
  await expect(page.getByText(/^Negócio fechado\./)).toBeVisible();
  await expect(button(page, "Ver imóvel")).toHaveCount(0);
  expect(asked).toEqual([]);
});

test("at 320 px, the notice of the closing holds the commission and the property", async ({ page }) => {
  await serve(page, { linked: true });
  await open(page, "/negocios/negocio", 320);
  await openClosing(page);
  await page.getByRole("dialog").getByRole("button", { name: "Fechar negócio" }).press("Enter");
  const notice = page.getByRole("listitem").filter({ hasText: "A comissão vai para o Financeiro" });
  await expect(notice).toBeVisible();
  for (const name of ["Ver comissões", "Ver imóvel"]) {
    const box = await notice.getByRole("button", { name }).boundingBox();
    expect(box?.height).toBeGreaterThanOrEqual(44);
    expect(box?.x).toBeGreaterThanOrEqual(0);
    expect((box?.x ?? 0) + (box?.width ?? 321)).toBeLessThanOrEqual(320);
  }
  const text = await notice.getByText(/^Negócio fechado\./).boundingBox();
  expect(text?.width).toBeGreaterThanOrEqual(190);
  const clipped = await notice.evaluate((element) => element.scrollWidth > element.clientWidth);
  expect(clipped).toBe(false);
  await expectAccessible(page, 320);
});
