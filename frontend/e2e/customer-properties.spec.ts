import type { Page } from "@playwright/test";
import { savedProfile } from "../features/profile/components/test-support";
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
const bia: Schemas["ContactDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000b1",
  version: 1,
  contact_type: "person",
  name: longName,
  whatsapp: "+5562999990000",
  profiles: [],
  labels: [],
  source: "capture",
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
};
const owned = Array.from({ length: 6 }, (_, index): Schemas["PropertySummaryDto"] => ({
  id: `imovel-${index}`,
  code: `IM-000${index + 1}`,
  status: (["available", "reserved", "sold", "rented", "off_market", "available"] as const)[index] ?? "available",
  title: index ? `Casa Exemplo ${index}` : longTitle,
  purpose: index ? "sale" : "sale_and_rent",
  category: "house",
  state: "GO",
  city: "Goiânia",
  district: "Centro",
  total_area_unit: "square_meter",
  sale_price_cents: index === 1 ? null : 99_999_999_999,
  rent_cents: index ? null : 99_999_999_999,
  updated_at: "2026-12-22T15:00:00Z",
  is_new_arrival: false,
}));

const property: Schemas["PropertyDto"] = {
  ...owned[0]!,
  id: "imovel",
  version: 1,
  title_is_manual: true,
  automatic_title: "Casa, Centro",
  guarantees: [],
  reference_points: [],
  missing: [],
  can_manage: false,
  has_price_history: false,
  created_at: "2026-12-22T15:00:00Z",
};

const referral: Schemas["PropertyReferralDetailsDto"] = {
  version: 1,
  state: "in_progress",
  referrer: { id: "caio", name: longName, is_anonymized: false },
  note: `Vizinha da casa ${"palavracomprida".repeat(5)}`,
  recorded_at: "2025-11-02T15:00:00Z",
  recorded_by: longName,
  registered_on: "2025-10-02",
  is_old: true,
};

const party = { contact_id: bia.id, name: longName, is_removed: false, has_left: false };
const rental: Schemas["PropertyRentalDto"] = {
  id: "locacao",
  version: 1,
  state: "in_force",
  kind: "commercial",
  landlords: [party],
  tenants: Array.from({ length: 10 }, (_, index) => ({ ...party, contact_id: `inquilino-${index}` })),
  guarantors: Array.from({ length: 10 }, (_, index) => ({ ...party, contact_id: `fiador-${index}`, is_removed: index === 0 })),
  removed_parties: 0,
  starts_on: "2026-01-01",
  term_started_on: "2026-01-01",
  ends_on: "2099-12-31",
  rent_cents: 99_999_999_999,
  condominium_fee_cents: 99_999_999_999,
  property_tax_cents: 99_999_999_999,
  due_day: 31,
  guarantee: "guarantor",
  guarantee_ends_on: "2099-12-31",
  adjustment_index: "IndiceInventadoDeNomeBemCompridoParaCaberEmUmaLinhaSoDeTela",
  next_adjustment_on: "2099-01-01",
  last_adjustment: null,
  management: {
    terms: { rent_receiver: "landlord", fee_cents: null, fee_percentage: "10", fee_base: "rent_and_charges", transfer_day: null },
    monthly_fee_cents: 29_999_999_999,
    rent_minus_fee_cents: 70_000_000_000,
  },
  brokerage_cents: 99_999_999_999,
  ending: null,
  notices: [],
  can_correct: true,
  can_adjust: true,
  can_undo_adjustment: false,
  can_renew: false,
  can_go_on_without_end: false,
  can_end: true,
  can_undo_ending: false,
  can_remove: true,
  created_at: "2026-01-01T12:00:00Z",
};

async function serve(page: Page, { total = 6, erased = false, hasOwner = true, losesOwner = false, hasRental = true, isReferred = false, features = {} as Partial<typeof owner>, rentalNow = {} as Partial<typeof rental> } = {}) {
  let isOnlyOwner = false;
  let undone: Partial<typeof rental> = {};
  let version = 1;
  const first = { contact_id: bia.id, name: longName, whatsapp: bia.whatsapp, is_removed: false, has_left: false };
  let owners = hasOwner ? [first] : [];
  const addresses: string[] = [];
  page.on("request", (request) => addresses.push(request.url()));
  const permissions = [...(owner.workspace?.permissions ?? []), "property:read", "property:write"];
  const user = { ...owner, ...features, properties_enabled: true, can_register_properties: true, workspace: { ...owner.workspace, permissions } };
  await page.route("**/api/**", async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname.replace("/api/", "");
    const method = request.method();
    const reply = (data: unknown) => route.fulfill({ json: { data } });
    const list = (data: unknown[]) =>
      route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length } } });
    if (path === "me") return reply(user);
    if (path.startsWith("finance")) return route.fallback();
    if (path === `properties/of-owner/${bia.id}`) return list(owned.slice(0, total));
    if (path === `properties/rentals-of/${bia.id}`) {
      const theirs = { rental_id: "locacao", property_id: "imovel", code: "IM-0042", title: longTitle, starts_on: "2026-02-01" };
      return list([
        { ...theirs, roles: ["landlord", "guarantor"], state: "in_force", ends_on: null, ended_on: null, is_property_removed: false },
        { ...theirs, rental_id: "outra", roles: ["tenant"], state: "ended", ends_on: null, ended_on: "2026-06-30", is_property_removed: true },
      ] satisfies Schemas["ContactRentalDto"][]);
    }
    if (path === "properties/imovel") {
      if (!erased) return reply({ ...property, version, ...(isReferred && { has_referrals: true }) });
      return reply({ ...property, title: "Casa, Goiânia", district: "", status: "off_market", anonymized_at: property.created_at });
    }
    if (path === "properties/imovel/referral") return reply({ details: referral });
    if (path === "properties/imovel/history") {
      return list([{ kind: "updated", sections: ["owners"], changed_at: property.created_at, changed_by: { name: "Ana Exemplo" } }]);
    }
    if (path === "properties/imovel/owners") {
      if (method === "PUT") {
        version += 1;
        owners = request
          .postDataJSON()
          .contact_ids.map((id: string) => owners.find(({ contact_id }) => contact_id === id) ?? { ...first, contact_id: id, name: "Caio Exemplo" });
      }
      return reply({ property_version: version, owners });
    }
    if (path === "properties/imovel/registry-number") return reply({ property_version: version, masked: "••.•45" });
    if (path === "properties/imovel/authorizations/situation") {
      return reply([{ purpose: "sale", standing: "expiring", starts_on: "2026-01-01", last_day: "2026-12-31" }]);
    }
    if (path === "properties/imovel/authorizations") {
      const authorization: Schemas["PropertyAuthorizationDto"] = {
        id: "autorizacao",
        version: 1,
        standing: "expiring",
        is_changeable: true,
        purpose: "sale",
        signers: [{ contact_id: "bia", name: longName, is_removed: false }],
        removed_signers: 1,
        given_to: "Corretora Exemplo de Nome Bastante Comprido",
        is_exclusive: true,
        exclusive_until: "2026-12-31",
        starts_on: "2026-01-01",
        ends_on: "2026-12-31",
        fee_cents: 99_999_999_999,
        file: { file_name: `${"autorizacao".repeat(10)}.pdf`, content_type: "application/pdf", size_bytes: 2048, sent_at: "2026-01-02T12:00:00Z" },
        created_at: "2026-01-01T12:00:00Z",
      };
      return reply([authorization, { ...authorization, id: "antiga", standing: "replaced", is_changeable: false }]);
    }
    if (path === "properties/imovel/rentals") {
      return route.fulfill({ json: { data: hasRental ? [{ ...rental, ...rentalNow, ...undone }] : [], meta: { page: 1, per_page: 20, total: hasRental ? 1 : 0 }, can_register: !hasRental } });
    }
    if (path === "properties/imovel/rentals/locacao/files") {
      const file = { content_type: "application/pdf", size_bytes: 20480, created_at: property.created_at, sent_by: null };
      const data: Schemas["PropertyRentalFileDto"][] = [
        { ...file, id: "a", kind: "contract", file_name: `${"contrato".repeat(12)}.pdf` },
        { ...file, id: "b", kind: "inspection", file_name: "vistoria.pdf" },
      ];
      return route.fulfill({ json: { data, can_send: true, can_remove: true } });
    }
    if (method === "DELETE" && path.startsWith("properties/imovel/rentals/locacao/adjustments/")) {
      undone = { last_adjustment: null, can_undo_adjustment: false };
      return reply({ ...rental, ...rentalNow, ...undone });
    }
    if (path === "properties/imovel/rentals/locacao/changes") {
      const adjustment = rentalNow.last_adjustment;
      const adjusted = { kind: "adjusted", fields: [], adjustment, changed_at: property.created_at, changed_by: null };
      return list([...(adjustment ? [adjusted] : []), { kind: "registered", fields: [], changed_at: property.created_at, changed_by: null }]);
    }
    if (path === "properties/imovel/documents") {
      const file = { kind: "registry_record", file_name: `${"matricula".repeat(12)}.pdf`, content_type: "application/pdf", size_bytes: 20480, created_at: property.created_at };
      return reply([{ ...file, id: "a" }, { ...file, id: "b", kind: "floor_plan" }]);
    }
    if (path === "properties/matches/registry-number") {
      return reply([{ id: "outro", code: "IM-0031", title: longTitle, district: "Centro", reason: "address" }]);
    }
    if (path === "contacts") {
      return list([bia, { ...bia, id: "caio", name: "Caio Exemplo" }]);
    }
    if (path === `contacts/${bia.id}`) return reply(bia);
    if (path === `contacts/${bia.id}/anonymize`) {
      const properties: Schemas["OwnedPropertyDto"][] = [
        { id: "so-dela", code: "IM-0001", title: longTitle, is_removed: false, has_left: false, has_other_owners: false },
        { id: "dos-dois", code: "IM-0002", title: longTitle, is_removed: false, has_left: false, has_other_owners: !isOnlyOwner },
      ];
      if (method === "POST") {
        // Like the API: it erases nothing that the page did not say it showed.
        if (losesOwner) isOnlyOwner = true;
        const body = request.postDataJSON() as Schemas["AnonymizeContactBody"];
        const erased = isOnlyOwner ? ["so-dela", "dos-dois"] : ["so-dela"];
        const isShown =
          erased.every((id) => body.erased_property_ids?.includes(id)) &&
          ["a", "b"].every((id) => body.erased_authorization_ids?.includes(id));
        if (isShown) return route.fulfill({ status: 204 });
        return route.fulfill({ status: 409, json: { error: { code: "conflict", field: null, message: "Mudou" } } });
      }
      const file = { property_id: "dos-dois", code: "IM-0002", is_removed: false, has_left: false };
      return reply({
        rentals: [],
        erased_rental_files: [],
        leaving_units: [],
        deals_with_other_people: [],
        same_person: [],
        arrived_from: [],
        properties,
        kept_property_files: [
          ...Array.from({ length: 30 }, (_, index) => ({
            ...file,
            id: `a${index}`,
            kind: "registry_record",
            file_name: `${"matricula".repeat(12)}-${index}.pdf`,
          })),
          { ...file, id: "b", property_id: "so-dela", code: "IM-0001", kind: "authorization", file_name: "assinada.pdf" },
          { ...file, id: "c", property_id: "removido", code: "IM-0003", is_removed: true, kind: "floor_plan", file_name: "planta.pdf" },
        ],
        kept_property_photos: [{ ...file, count: 12 }],
        erased_property_authorizations: [{ ...file, ids: ["a", "b"], count: 2, signed_files: 1 }],
        erases_waiting_files: false,
        waits_for_rental: false,
        kept_property_authorizations: [{ ...file, property_id: "so-dela", code: "IM-0001", count: 1, signed_files: 1 }],
      } satisfies Schemas["AnonymizationPreviewDto"]);
    }
    if (["labels", "stages", "contact-documents"].includes(path)) return reply([]);
    if (path === "deals") return route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 }, counts: dealCounts([]) } });
    if (["follow-ups", "members"].includes(path) || /\/(timeline|consents)$/.test(path)) return list([]);
    return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } });
  });
  return addresses;
}

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
}

const record = `/clientes/${bia.id}`;
const referralForms = [
  ["Editar indicação", "Indicado por", "Salvar"],
  ["Marcar como não válida", "Marcar como não válida", "Marcar como não válida"],
  ["Remover indicação", "Remover indicação", "Remover indicação"],
] as const;
const region = (page: Page, name: string) => page.getByRole("region", { name, exact: true });

test("the record of a customer leads to the rental at 320px", async ({ page }) => {
  await serve(page);
  await open(page, record, 320);
  await region(page, "Locações").getByRole("link").press("Enter");
  await expect(page).toHaveURL(/\/imoveis\/imovel\?locacao=locacao$/);
  await expect(region(page, "Locação").getByText("Em vigor").first()).toBeVisible();
});

for (const { losesOwner, width } of [
  { losesOwner: false, width: 360 },
  { losesOwner: true, width: 360 },
  { losesOwner: true, width: 320 },
]) {
  test(`anonymizing ${losesOwner ? "asks again when another property goes too" : "erases what the sheet showed"} at ${width}px`, async ({ page }) => {
    await serve(page, { losesOwner });
    await open(page, record, width);
    await page.getByRole("button", { name: "Anonimizar" }).click();
    const dialog = page.getByRole("dialog");
    const confirmation = dialog.getByRole("textbox", { name: /^Digite/ });
    await confirmation.fill(longName);
    await dialog.getByRole("button", { name: "Anonimizar" }).click();
    if (losesOwner) {
      const alert = dialog.getByText(/^O que será apagado mudou/);
      await expect(alert).toBeInViewport({ ratio: 0.99 });
      // Neither the title nor the buttons of the sheet, which stay in place, are over it.
      const isCovered = await alert.evaluate((element) => {
        const { left, top, bottom } = element.getBoundingClientRect();
        return [top + 1, bottom - 1].some((y) => !element.contains(document.elementFromPoint(left + 1, y)));
      });
      expect(isCovered).toBe(false);
      // The list is long: the field where the person was is now out of sight.
      await expect(confirmation).not.toBeInViewport();
      await expect(dialog.getByRole("list", { name: /Quase tudo é apagado/ }).getByRole("listitem")).toHaveCount(2);
      await expect(confirmation).toHaveValue("");
      await expectAccessible(page, width);
      await confirmation.fill(longName);
      await dialog.getByRole("button", { name: "Anonimizar" }).click();
    }
    await expect(page.getByText("Dados apagados.")).toBeVisible();
  });
}

for (const width of [320, 360, 768, 1024, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`what a customer owns has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await open(page, record, width, colorScheme);
      const block = region(page, "Imóveis");
      await expect(block.getByRole("listitem")).toHaveCount(5);
      await block.getByRole("button", { name: "Ver todos (6)" }).press("Enter");
      await expect(block.getByRole("listitem")).toHaveCount(6);
      await expect(block.getByRole("listitem").last()).toBeFocused();
      const rentals = region(page, "Locações");
      await expect(rentals.getByRole("listitem")).toHaveCount(2);
      await expect(rentals.getByRole("link")).toHaveCount(1);
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Anonimizar" }).press("Enter");
      const dialog = page.getByRole("dialog");
      await expect(dialog.getByRole("heading", { name: "Imóveis desta pessoa" })).toBeVisible();
      await expect(dialog.getByRole("link", { name: /IM-0002/ })).toHaveCount(3);
      await expect(dialog.getByRole("list", { name: "Arquivos e fotos que ficam" })).toContainText("12 fotos");
      // Thirty files do not put the confirmation out of reach.
      const confirmation = dialog.getByRole("textbox", { name: /^Digite/ });
      await confirmation.focus();
      await expect(confirmation).toBeInViewport();
      await confirmation.fill("outro nome");
      await expect(confirmation).toHaveValue("outro nome");
      await expectAccessible(page, width);
    });

    test(`the authorization of a property has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await open(page, "/imoveis/imovel", width, colorScheme);
      await openAll(page);
      const section = region(page, "Autorização para anunciar");
      await section.getByRole("button", { name: "Autorizações anteriores (1)" }).press("Enter");
      await expect(section.getByText("Substituída")).toBeVisible();
      await expectAccessible(page, width);
      await section.getByRole("button", { name: "Registrar autorização" }).press("Enter");
      const registering = page.getByRole("dialog", { name: "Registrar autorização" });
      await registering.getByRole("button", { name: "Continuar" }).press("Enter");
      await expect(registering.getByText("Informe a quem a autorização foi dada.")).toBeVisible();
      await expectAccessible(page, width);
      await registering.getByRole("checkbox").first().check();
      await registering.getByLabel("A quem foi dada").fill("Imobiliária Inventada");
      await registering.getByRole("button", { name: "Continuar" }).click();
      await registering.getByRole("radio", { name: "Tem data para acabar" }).click();
      await registering.getByRole("radio", { name: "Sim" }).click();
      await expect(registering.getByRole("button", { name: "Continuar" })).toBeEnabled();
      await registering.getByRole("button", { name: "Continuar" }).press("Enter");
      await expect(registering.getByLabel("Início")).toHaveAttribute("aria-invalid", "true");
      await expectAccessible(page, width);
      await registering.getByLabel("Início").fill("2026-01-01");
      await registering.getByLabel("Fim", { exact: true }).fill("2027-12-31");
      await registering.getByRole("radio", { name: "Venda", exact: true }).click();
      await registering.getByRole("button", { name: "Continuar" }).click();
      await registering.getByRole("radio", { name: "Em reais" }).click();
      await registering.getByRole("button", { name: "Salvar" }).click();
      await expect(registering.getByLabel("Honorários em reais")).toHaveAttribute("aria-invalid", "true");
      await expectAccessible(page, width);
      await page.keyboard.press("Escape");
      await page.getByRole("button", { name: "Descartar" }).press("Enter");
      await expect(section.getByRole("button", { name: "Registrar autorização" })).toBeFocused();
      await section.getByRole("button", { name: /^Mais ações/ }).first().press("Enter");
      await expectAccessible(page, width);
      await section.getByRole("button", { name: /^Trocar arquivo/ }).first().press("Enter");
      const replacing = page.getByRole("dialog", { name: "Arquivo assinado" });
      await replacing.getByRole("button", { name: "Trocar arquivo assinado" }).press("Enter");
      await expect(replacing.getByText("Confirme para trocar o arquivo.")).toBeVisible();
      await expectAccessible(page, width);
      await page.keyboard.press("Escape");
      await expect(replacing).toBeHidden();
      // The sheet gives the focus back a step after it leaves, and would take the key.
      await expect(section.getByRole("button", { name: /^Trocar arquivo/ }).first()).toBeFocused();
      await section.getByRole("button", { name: /^Encerrar/ }).press("Enter");
      await expect(page.getByLabel("Último dia")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`the sections of a property have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await open(page, "/imoveis/imovel", width, colorScheme);
      await openAll(page);
      await expect(region(page, "Proprietários").getByRole("link", { name: longName, exact: true })).toBeVisible();
      await expect(region(page, "Matrícula").getByRole("button", { name: /^Mostrar/ })).toBeVisible();
      await expect(region(page, "Arquivos").getByRole("listitem")).toHaveCount(2);
      await region(page, "Arquivos").getByRole("button", { name: "Escolher arquivo" }).press("Enter");
      await expect(page.getByText("Escolha o tipo do documento.")).toBeVisible();
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Adicionar proprietário" }).press("Enter");
      const adding = page.getByRole("dialog", { name: "Adicionar proprietário" });
      await adding.getByRole("searchbox").fill("ex");
      await expect(adding.getByText(/Já é proprietário/)).toBeVisible();
      await expectAccessible(page, width);
      await adding.getByRole("button", { name: "Cadastrar novo cliente" }).press("Enter");
      await adding.getByRole("button", { name: "Salvar" }).press("Enter");
      await expect(adding.getByText("Informe um WhatsApp válido.")).toBeVisible();
      await expectAccessible(page, width);
      await page.keyboard.press("Escape");
      await page.getByRole("button", { name: "Descartar" }).press("Enter");
      await expect(page.getByRole("button", { name: "Adicionar proprietário" })).toBeFocused();
      await page.getByRole("button", { name: /^Alterar/ }).press("Enter");
      const editing = page.getByRole("dialog", { name: "Editar Matrícula" });
      await editing.getByLabel("Número da matrícula").fill("12.345");
      await editing.getByRole("button", { name: "Salvar" }).press("Enter");
      await expect(editing.getByRole("button", { name: "Salvar mesmo assim" })).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

for (const width of [320, 1280]) {
  test(`a property whose owner was anonymized has no axe violations at ${width}px`, async ({ page }) => {
    const addresses = await serve(page, { erased: true });
    await open(page, "/imoveis/imovel", width);
    await expect(page.getByText(/foram apagados a pedido do proprietário/)).toBeVisible();
    await expect(page.getByRole("button", { name: /^Editar|Mudar situação/ })).toHaveCount(0);
    await expectAccessible(page, width);
    // The page asks for the situation together with the property, before knowing that its data was erased.
    const asked = addresses.filter((address) => /owners|registry-number|documents|authorizations/.test(address));
    expect(asked).toEqual([expect.stringMatching(/\/authorizations\/situation$/)]);
  });
}

for (const width of [320, 1280]) {
  test(`who referred the property and its forms have no axe violations at ${width}px`, async ({ page }) => {
    await serve(page, { isReferred: true });
    await open(page, "/imoveis/imovel", width);
    await openAll(page);
    const block = region(page, "Indicado por");
    await expect(block.getByRole("link", { name: longName, exact: true })).toBeVisible();
    await expect(block.getByText("Este imóvel já estava cadastrado em 02/10/2025.")).toBeVisible();
    await expectAccessible(page, width);
    for (const [action, title] of referralForms) {
      const button = block.getByRole("button", { name: action });
      await button.press("Enter");
      const form = page.getByRole("dialog", { name: title });
      await expect(form).toBeVisible();
      await expectAccessible(page, width);
      await page.keyboard.press("Escape");
      await expect(form).toBeHidden();
      await expect(button).toBeFocused();
    }
  });
}

test("a property with every section on goes on working when one of them fails, at 320px", async ({ page }) => {
  await serve(page, { isReferred: true, features: { catalogue_enabled: true, property_match_enabled: true, ad_texts_enabled: true } });
  await page.route("**/api/profile", (route) => route.fulfill({ json: { data: savedProfile } }));
  await page.route("**/api/properties/imovel/matching-contacts?*", (route) => {
    const search = { purpose: "sale" as const, city: "Goiânia", state: "GO", districts: ["Centro"], categories: ["house" as const] };
    const data: Schemas["MatchingContactDto"][] = [{ contact_id: bia.id, name: longName, search }];
    return route.fulfill({ json: { data, is_available: true, meta: { page: 1, per_page: 10, total: 1 } } });
  });
  await page.route("**/api/properties/imovel/ad-texts", (route) => {
    const text = { channel: "portal" as const, text: "palavracomprida".repeat(10), version: 1, has_changed_property: false, warnings: [] };
    return route.fulfill({ json: { data: { source_hash: "0".repeat(64), texts: [text] } satisfies Schemas["PropertyAdTextsDto"] } });
  });
  let isBroken = true;
  await page.route("**/api/catalogue/desk?*", (route) =>
    isBroken
      ? route.fulfill({ status: 500, json: { error: { code: "internal", message: "Erro" } } })
      : route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 } } }),
  );
  await open(page, "/imoveis/imovel", 320);
  await openAll(page);
  const catalogue = region(page, "Catálogo");
  // Only after the reading was tried three times.
  await expect(catalogue.getByText("Não foi possível carregar o estado no catálogo.")).toBeVisible({ timeout: 15_000 });
  await expect(region(page, "Indicado por").getByRole("link", { name: longName, exact: true })).toBeVisible();
  await expect(region(page, "Quem procura um imóvel como este").getByRole("link", { name: longName })).toBeVisible();
  await expect(region(page, "Textos do anúncio").getByRole("button", { name: "Copiar texto do portal" })).toBeVisible();
  await expectAccessible(page, 320);
  isBroken = false;
  await catalogue.getByRole("button", { name: "Tentar novamente" }).press("Enter");
  await expect(catalogue.getByText("Este imóvel não está no catálogo.")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Catálogo", exact: true })).toBeFocused();
});

test("writes to the owner from the property at 320px", async ({ page }) => {
  await serve(page);
  await open(page, "/imoveis/imovel", 320);
  await openAll(page);
  const owners = region(page, "Proprietários");
  for (const [name, address] of [[/^Escrever no WhatsApp: /, "https://wa.me/"], [/^Ligar: /, "tel:+"]] as const) {
    const link = owners.getByRole("link", { name });
    await expect(link).toHaveAttribute("href", `${address}${bia.whatsapp!.replace(/\D/g, "")}`);
  }
  await expectAccessible(page, 320);
});

test("a property without an owner says what is missing and leads to where one is added", async ({ page }) => {
  await serve(page, { hasOwner: false });
  await open(page, "/imoveis/imovel", 320);
  await page.getByRole("button", { name: "Falta 1 dado" }).press("Enter");
  await expectAccessible(page, 320);
  await page.getByRole("button", { name: "Proprietário", exact: true }).press("Enter");
  await expect(page.getByRole("button", { name: "Adicionar proprietário" })).toBeFocused();
  await expect(page.getByRole("button", { name: "Adicionar proprietário" })).toBeInViewport();
});

test("a customer with one property has nothing more to show", async ({ page }) => {
  await serve(page, { total: 1 });
  await open(page, record, 360);
  await expect(region(page, "Imóveis").getByRole("listitem")).toHaveCount(1);
  await expect(page.getByRole("button", { name: /Ver todos/ })).toHaveCount(0);
  await page.getByRole("combobox", { name: "Ir para" }).selectOption("Imóveis");
  await page.getByRole("button", { name: "Ir para a seção" }).press("Enter");
  await expect(page.getByRole("heading", { name: "Imóveis" })).toBeFocused();
});

test("an owner is added and taken out by keyboard, and no name or number goes to an address or notice", async ({ page }) => {
  const addresses = await serve(page);
  await open(page, "/imoveis/imovel", 360);
  await openAll(page);
  await page.getByRole("button", { name: "Adicionar proprietário" }).press("Enter");
  const dialog = page.getByRole("dialog", { name: "Adicionar proprietário" });
  await dialog.getByRole("searchbox").fill("exemplo");
  await dialog.getByRole("button", { name: /^Caio Exemplo/ }).press("Enter");
  await expect(dialog.getByRole("button", { name: "Salvar" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.locator("#proprietario-caio")).toBeFocused();
  await expect(page.getByText("Proprietário adicionado.")).toBeVisible();
  await page.getByRole("button", { name: /^Tirar deste imóvel.*Caio Exemplo$/ }).press("Enter");
  await page.getByRole("alertdialog").getByRole("button", { name: "Tirar", exact: true }).press("Enter");
  await expect(region(page, "Proprietários").getByRole("listitem")).toHaveCount(1);
  await expect(page.getByRole("heading", { name: "Proprietários" })).toBeFocused();
  await expect(page.getByText("Proprietário removido do imóvel.")).toBeVisible();
  await page.getByRole("button", { name: /^Alterar/ }).press("Enter");
  const editing = page.getByRole("dialog", { name: "Editar Matrícula" });
  await editing.getByLabel("Número da matrícula").fill("12.345");
  await editing.getByRole("button", { name: "Salvar" }).press("Enter");
  await expect(editing.getByRole("button", { name: "Salvar mesmo assim" })).toBeVisible();
  expect(addresses.filter((address) => /12\.?345|Caio|Inventada/.test(decodeURIComponent(address)))).toEqual([]);
  await expect(page).toHaveTitle(/^Imóvel · /);
});

test("an erasure takes the place of a page that is sending a photo in another tab, without a question", async ({ page, context }) => {
  await serve(page, { total: 1 });
  const tab = await context.newPage();
  await serve(tab);
  let isErased = false;
  let startSending = () => {};
  const isSending = new Promise<void>((resolve) => (startSending = resolve));
  await tab.route(/\/api\/properties\/imovel\/photos/, (route) => {
    // The photo is never answered: it is on its way when the erasure comes.
    if (route.request().method() === "POST") return startSending();
    return route.fulfill({ json: { data: [], meta: { version: 1 } } });
  });
  await tab.route("**/api/properties/imovel", (route) => {
    if (!isErased) return route.fallback();
    const erased = { ...property, title: "Casa, Goiânia", district: "", status: "off_market", anonymized_at: property.created_at };
    return route.fulfill({ json: { data: erased } });
  });
  const questions: string[] = [];
  tab.on("dialog", (dialog) => {
    questions.push(dialog.type());
    void dialog.dismiss();
  });
  await open(tab, "/imoveis/imovel", 1280);
  await openAll(tab);
  await expect(region(tab, "Proprietários").getByRole("link", { name: longName, exact: true })).toBeVisible();
  await tab.locator('input[type="file"][multiple]').setInputFiles({ name: "1.jpg", mimeType: "image/jpeg", buffer: Buffer.from("foto") });
  await isSending;
  await expect(tab.getByText("Enviando. Falta 1 foto.")).toBeVisible();
  const loadedAt = await tab.evaluate(() => performance.timeOrigin);
  await tab.evaluate(() => setTimeout(() => window.location.reload()));
  await expect.poll(() => questions).toEqual(["beforeunload"]);
  await expect(tab.getByText("Enviando. Falta 1 foto.")).toBeVisible();

  await page.bringToFront();
  await open(page, record, 1280);
  await page.getByRole("button", { name: "Anonimizar" }).press("Enter");
  const name = page.getByRole("dialog").getByLabel(`Digite ${longName} para confirmar`);
  await name.fill(longName);
  isErased = true;
  await name.press("Enter");
  await expect(tab.getByText("O que você estava digitando ou enviando pode não ter sido salvo. Confira antes de repetir.")).toBeVisible();
  await expect(tab.getByRole("heading", { level: 1, name: "Casa, Goiânia" })).toBeVisible();
  expect(await tab.evaluate(() => performance.timeOrigin)).not.toBe(loadedAt);
  expect(await tab.content()).not.toContain(longName);
  expect(questions).toEqual(["beforeunload"]);
});

for (const width of [320, 1280]) {
  test(`registering a rental at ${width} px goes by steps, and opens the closed group of what was refused`, async ({ page }) => {
    await serve(page, { hasRental: false });
    await open(page, "/imoveis/imovel", width);
    await openAll(page);
    await page.getByRole("button", { name: "Registrar locação" }).click();
    const sheet = page.getByRole("dialog", { name: "Registrar locação" });
    const step = (name: string) => sheet.getByRole("heading", { level: 3, name, exact: true });
    const next = async (title: string) => {
      await sheet.getByRole("button", { name: "Continuar" }).click();
      await expect(step(title)).toBeFocused();
      await expectAccessible(page, width);
    };
    await sheet.getByRole("button", { name: "Continuar" }).click();
    await expect(sheet.getByText("Escolha o tipo de locação.")).toBeVisible();
    await expect(sheet.getByRole("radio", { name: "Residencial" })).toBeFocused();
    await expectAccessible(page, width);
    await sheet.getByRole("radio", { name: "Residencial" }).click();
    await sheet.getByLabel("Início").fill("2027-01-01");
    await sheet.getByRole("radio", { name: "Sem prazo" }).click();
    await next("Pessoas");
    await sheet.getByLabel("Buscar cliente").fill("Caio");
    await sheet.getByRole("button", { name: /^Caio Exemplo/ }).click();
    await next("Valores");
    await sheet.getByLabel("Dia do vencimento").fill("5");
    await next("Administração");
    await sheet.getByRole("radio", { name: "Não", exact: true }).click();
    await next("Comissão, garantia e reajuste (opcional)");
    await expect(sheet.getByText("Não vai sozinha para o Financeiro. Quando receber, lance lá só se ela não veio pelo extrato nem está em Comissões.")).toBeVisible();
    const group = sheet.getByRole("button", { name: /^Reajuste/ });
    await group.click();
    await sheet.getByLabel("Índice").fill("x".repeat(61));
    await group.click();
    // From the step before, the first one that can register.
    await sheet.getByRole("button", { name: "Voltar" }).click();
    await expect(step("Administração")).toBeFocused();
    await sheet.getByRole("button", { name: "Registrar locação" }).click();
    await expect(sheet.getByLabel("Índice")).toBeFocused();
    await expect(sheet.getByLabel("Índice")).toBeInViewport();
  });
}

for (const width of [320, 1280]) {
  test(`adjusting and correcting a rental at ${width} px fits and is accessible`, async ({ page }) => {
    await serve(page);
    await open(page, "/imoveis/imovel", width);
    await openAll(page);
    await page.getByRole("button", { name: /^Reajustar/ }).click();
    const adjusting = page.getByRole("dialog", { name: "Reajustar aluguel" });
    await adjusting.getByRole("radio", { name: "Porcentagem" }).click();
    await adjusting.getByLabel("Reajuste (%)").fill("-1,5");
    await adjusting.getByLabel("Vale a partir de").fill("2026-06-01");
    await adjusting.getByRole("button", { name: "Salvar reajuste" }).click();
    await expect(adjusting.getByText("Confirme a redução.")).toBeVisible();
    await expect(adjusting.getByText("Confirme o reajuste antes de um ano.")).toBeVisible();
    await expectAccessible(page, width);

    await open(page, "/imoveis/imovel", width);
    await openAll(page);
    await page.getByRole("button", { name: /^Mais ações da locação/ }).click();
    await page.getByRole("button", { name: /^Dados do contrato da locação/ }).click();
    await expect(page.getByText(rental.adjustment_index!, { exact: true })).toBeVisible();
    await expectAccessible(page, width);
    await page.getByRole("button", { name: /^Corrigir dados da locação/ }).click();
    const correcting = page.getByRole("dialog", { name: "Corrigir locação" });
    const groups = correcting.locator("button[aria-expanded]");
    await expect(correcting.getByRole("button", { name: /^Garantia/ })).toHaveAttribute("aria-expanded", "false");
    await expectAccessible(page, width);
    for (const group of (await groups.all()).reverse()) await group.click();
    await expect(correcting.getByLabel("Tipo de garantia")).toBeVisible();
    await expectAccessible(page, width);
  });
}

test("the files of an ended rental are asked for only when they are opened, at 320px", async ({ page }) => {
  const addresses = await serve(page, {
    rentalNow: { state: "ended", ending: { ended_on: "2026-06-30" }, can_adjust: false, can_end: false },
  });
  const asked = () => addresses.filter((address) => address.endsWith("/rentals/locacao/files"));
  await open(page, "/imoveis/imovel", 320);
  await openAll(page);
  await page.getByRole("button", { name: "Locações anteriores (1)" }).press("Enter");
  const files = page.getByRole("button", { name: /^Arquivos da locação/ });
  await expect(files).toContainText("Abra para ver");
  await expectAccessible(page, 320);
  expect(asked()).toEqual([]);
  await files.press("Enter");
  await expect(page.getByRole("button", { name: "Abrir vistoria.pdf (nova aba)" })).toBeVisible();
  expect(asked()).toHaveLength(1);
  await expectAccessible(page, 320);
});

test("undoing an adjustment lands on its row, after the question left with its animation", async ({ page }) => {
  const last = { id: "ultimo", old_rent_cents: 250_000, new_rent_cents: 262_050, percentage: "4.82", starts_on: "2026-06-01" };
  await serve(page, { rentalNow: { last_adjustment: last, can_undo_adjustment: true } });
  await open(page, "/imoveis/imovel", 360);
  await openAll(page);
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.getByRole("button", { name: /^Mais ações da locação/ }).press("Enter");
  await page.getByRole("button", { name: /^Histórico da locação/ }).press("Enter");
  await page.getByRole("button", { name: "Desfazer reajuste" }).press("Enter");
  await page.getByRole("alertdialog").getByRole("button", { name: "Desfazer" }).press("Enter");
  await expect(page.getByRole("alertdialog")).toBeHidden();
  await expect(page.getByRole("button", { name: "Desfazer reajuste" })).toBeHidden();
  await expect(page.getByRole("listitem").filter({ hasText: /^Aluguel reajustado: / })).toBeFocused();
});

for (const width of [320, 1280]) {
  test(`the end of a rental at ${width} px fits and is accessible`, async ({ page }) => {
    await serve(page, {
      rentalNow: { state: "end_passed", ends_on: "2026-11-30", can_renew: true, can_go_on_without_end: true },
    });
    await open(page, "/imoveis/imovel", width);
    const alert = page.getByRole("note").filter({ hasText: "O prazo da locação terminou em 30/11/2026." });
    await expect(alert.getByRole("button")).toHaveCount(3);
    await expectAccessible(page, width);
    await alert.getByRole("button", { name: "Encerrar" }).click();
    const sheet = page.getByRole("dialog", { name: "Encerrar locação" });
    await sheet.getByLabel("Data do encerramento").fill("2026-06-30");
    await expect(sheet.getByRole("heading", { name: "Multa proporcional" })).toBeVisible();
    await expectAccessible(page, width);
  });
}

for (const how of ["with the page in sight", "on the way back"]) {
  for (const isTyped of [true, false]) {
    test(`the registry number is not seen any more ${how}, ${isTyped ? "typed" : "untouched"}: the sheet goes and says so, at 320px`, async ({ page }) => {
      await serve(page);
      let isAllowed = true;
      await page.route("**/api/me", async (route) => {
        if (isAllowed) return route.fallback();
        const workspace = { ...owner.workspace, permissions: ["customer:read", "customer:write", "property:read", "property:write"] };
        return route.fulfill({ json: { data: { ...owner, properties_enabled: true, can_register_properties: true, workspace } } });
      });
      await open(page, record, 320);
      await expect(region(page, "Imóveis").getByRole("link").first()).toBeVisible();
      // Inside the app, so that going back hides the page instead of closing it.
      await page.evaluate(() => (window as unknown as { next: { router: { push: (to: string) => void } } }).next.router.push("/imoveis/imovel"));
      const title = page.locator("h1:visible", { hasText: longTitle });
      await expect(title).toBeVisible();
      await openAll(page);
      await page.getByRole("button", { name: /^Alterar/ }).click();
      const box = page.getByRole("dialog", { name: "Editar Matrícula" }).getByLabel("Número da matrícula");
      await expect(box).toBeVisible();
      if (isTyped) await box.fill("12.345");
      if (how === "on the way back") {
        await page.goBack();
        await expect(page).toHaveURL(new RegExp(`${record}$`));
      }
      // Both pages have this section. It goes away when the page knows about the permission, and not only when the answer arrives.
      const files = page.locator("#arquivos").filter({ visible: true });
      await expect(files).toHaveCount(1);
      isAllowed = false;
      await page.evaluate(() => window.dispatchEvent(new Event("focus")));
      await expect(files).toHaveCount(0);
      if (how === "on the way back") await page.goForward();
      const lost = "Você não tem mais acesso aos documentos.";
      await expect(page.getByText(lost)).toHaveText(isTyped ? `${lost} O que você digitou não foi salvo.` : lost);
      await expect(page.getByRole("dialog")).toHaveCount(0);
      await expect(page.getByRole("region", { name: "Matrícula" })).toHaveCount(0);
      await expect(title).toBeFocused();
    });
  }
}

test.describe("with the text of the browser at 200%, at 320px", () => {
  test.beforeEach(({ page }) => largeText(page));

  test("nothing of the rental, of what is beside it and of its forms is lost", async ({ page }) => {
    await serve(page);
    await open(page, "/imoveis/imovel", 320);
    await openAll(page);
    await expect(region(page, "Proprietários").getByRole("link", { name: longName, exact: true })).toBeVisible();
    await expect(region(page, "Arquivos").getByRole("listitem")).toHaveCount(2);
    const adjust = page.getByRole("button", { name: /^Reajustar/ });
    await expect(adjust).toBeVisible();
    await expectNothingLost(page);
    await adjust.click();
    const adjusting = page.getByRole("dialog", { name: "Reajustar aluguel" });
    await adjusting.getByRole("radio", { name: "Porcentagem" }).click();
    await adjusting.getByLabel("Reajuste (%)").fill("-1,5");
    await adjusting.getByLabel("Vale a partir de").fill("2026-06-01");
    await adjusting.getByRole("button", { name: "Salvar reajuste" }).click();
    await expect(adjusting.getByText("Confirme a redução.")).toBeVisible();
    await expectNothingLost(page, adjusting.getByRole("button", { name: "Salvar reajuste" }));

    await open(page, "/imoveis/imovel", 320);
    await openAll(page);
    await page.getByRole("button", { name: /^Mais ações da locação/ }).click();
    await page.getByRole("button", { name: /^Dados do contrato da locação/ }).click();
    await expect(page.getByText(rental.adjustment_index!, { exact: true })).toBeVisible();
    await expectNothingLost(page);
    await page.getByRole("button", { name: /^Corrigir dados da locação/ }).click();
    const correcting = page.getByRole("dialog", { name: "Corrigir locação" });
    await expect(correcting.getByRole("button", { name: /^Garantia/ })).toHaveAttribute("aria-expanded", "false");
    await expectNothingLost(page, correcting.getByRole("button", { name: "Salvar correção" }));
    for (const group of (await correcting.locator("button[aria-expanded]").all()).reverse()) await group.click();
    await expect(correcting.getByLabel("Tipo de garantia")).toBeVisible();
    await expectNothingLost(page, correcting.getByRole("button", { name: "Salvar correção" }));
  });

  test("nothing of who referred the property and of its forms is lost", async ({ page }) => {
    await serve(page, { isReferred: true });
    await open(page, "/imoveis/imovel", 320);
    await openAll(page);
    const block = region(page, "Indicado por");
    await expect(block.getByRole("link", { name: longName, exact: true })).toBeVisible();
    await expectNothingLost(page);
    for (const [action, title, save] of referralForms) {
      await block.getByRole("button", { name: action }).press("Enter");
      const form = page.getByRole("dialog", { name: title });
      await expectNothingLost(page, form.getByRole("button", { name: save }));
      await page.keyboard.press("Escape");
      await expect(form).toBeHidden();
    }
  });

  test("nothing of registering a rental is lost", async ({ page }) => {
    await serve(page, { hasRental: false });
    await open(page, "/imoveis/imovel", 320);
    await openAll(page);
    await page.getByRole("button", { name: "Registrar locação" }).click();
    const sheet = page.getByRole("dialog", { name: "Registrar locação" });
    const save = sheet.getByRole("button", { name: "Registrar locação" });
    const next = sheet.getByRole("button", { name: "Continuar" });
    await next.click();
    await expect(sheet.getByText("Escolha o tipo de locação.")).toBeVisible();
    await expectNothingLost(page, next);
    await sheet.getByRole("radio", { name: "Residencial" }).click();
    await sheet.getByLabel("Início").fill("2027-01-01");
    await sheet.getByRole("radio", { name: "Sem prazo" }).click();
    await next.click();
    await sheet.getByLabel("Buscar cliente").fill("Caio");
    await sheet.getByRole("button", { name: /^Caio Exemplo/ }).click();
    await expectNothingLost(page, next);
    await next.click();
    await sheet.getByLabel("Dia do vencimento").fill("5");
    await expectNothingLost(page, next);
    await next.click();
    await sheet.getByRole("radio", { name: "Sim", exact: true }).click();
    await sheet.getByRole("radio", { name: "Passa pela minha conta" }).click();
    await expectNothingLost(page, next);
    await expectNothingLost(page, save);
    await next.click();
    await expect(sheet.getByRole("heading", { name: "Comissão, garantia e reajuste (opcional)" })).toBeFocused();
    await expectNothingLost(page, save);
  });

  test("nothing of the end of a rental is lost", async ({ page }) => {
    await serve(page, {
      rentalNow: { state: "end_passed", ends_on: "2026-11-30", can_renew: true, can_go_on_without_end: true },
    });
    await open(page, "/imoveis/imovel", 320);
    const alert = page.getByRole("note").filter({ hasText: "O prazo da locação terminou em 30/11/2026." });
    await expect(alert.getByRole("button")).toHaveCount(3);
    await expectNothingLost(page);
    await alert.getByRole("button", { name: "Encerrar" }).click();
    const sheet = page.getByRole("dialog", { name: "Encerrar locação" });
    await sheet.getByLabel("Data do encerramento").fill("2026-06-30");
    await expect(sheet.getByRole("heading", { name: "Multa proporcional" })).toBeVisible();
    await expectNothingLost(page, sheet.getByRole("button", { name: "Encerrar locação" }));
  });
});
