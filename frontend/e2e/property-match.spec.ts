import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { dealCounts } from "./deal-counts";
import { openAll, openRecordRows } from "./record-rows";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];

test.beforeEach(({ context }) => openRecordRows(context));

const at = "2026-12-20T15:00:00Z";
const longTitle = "Apartamento de 3 quartos no Residencial Inventado, com título bem comprido para caber em duas linhas";
const bia: Schemas["ContactDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000b1",
  version: 1,
  contact_type: "person",
  name: "Bia Inventada de Sobrenome Bastante Comprido Para Caber",
  whatsapp: "+5562999990000",
  profiles: [],
  labels: [],
  source: "capture",
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
};
const flat: Schemas["PropertyDto"] = {
  id: "imovel",
  version: 1,
  code: "IM-0042",
  status: "available",
  title: longTitle,
  title_is_manual: true,
  automatic_title: "Apartamento, Setor Bueno",
  purpose: "sale",
  category: "apartment",
  state: "GO",
  city: "Goiânia",
  district: "Setor Bueno",
  bedrooms: 3,
  sale_price_cents: 48_000_000,
  total_area_unit: "square_meter",
  guarantees: [],
  reference_points: [],
  missing: [],
  can_manage: false,
  has_price_history: false,
  created_at: at,
  updated_at: at,
};

async function serve(page: Page) {
  let stored: Schemas["StoredPropertySearchDto"] | null = null;
  const sent: Schemas["SavePropertySearchBody"][] = [];
  const permissions = [...(owner.workspace?.permissions ?? []), "property:read"];
  const user = {
    ...owner,
    properties_enabled: true,
    property_match_enabled: true,
    workspace: { ...owner.workspace, permissions },
  };
  await page.route("**/api/**", async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname.replace("/api/", "");
    const meta = (total: number) => ({ page: 1, per_page: 10, total });
    const reply = (data: unknown) => route.fulfill({ json: { data } });
    const list = (data: unknown[]) => route.fulfill({ json: { data, meta: meta(data.length) } });
    if (path === "me") return reply(user);
    if (path.startsWith("finance")) return route.fallback();
    if (path === `contacts/${bia.id}`) return reply(bia);
    if (path === `contacts/${bia.id}/property-search`) {
      if (request.method() === "GET") return reply(stored);
      const body: Schemas["SavePropertySearchBody"] = request.postDataJSON();
      sent.push(body);
      stored = { version: (stored?.version ?? 0) + 1, search: body.search };
      return route.fulfill({ status: 204 });
    }
    if (path === `contacts/${bia.id}/matching-properties`) {
      const { id, code, title, category, state, city, district, bedrooms, sale_price_cents } = flat;
      return list([
        { id, code, title, category, state, city, district, bedrooms, sale_price_cents, is_for_sale: true, is_for_rent: false },
      ] satisfies Schemas["MatchingPropertyDto"][]);
    }
    if (path === "properties/imovel") return reply(flat);
    if (path === "properties/imovel/matching-contacts") {
      const data: Schemas["MatchingContactDto"][] = stored ? [{ contact_id: bia.id, name: bia.name, search: stored.search }] : [];
      return route.fulfill({ json: { data, is_available: true, meta: meta(data.length) } });
    }
    if (["labels", "stages", "contact-documents"].includes(path)) return reply([]);
    if (path === "deals") return route.fulfill({ json: { data: [], meta: meta(0), counts: dealCounts([]) } });
    if (["follow-ups", "members"].includes(path) || /\/(timeline|consents)$/.test(path)) return list([]);
    return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } });
  });
  return sent;
}

for (const [width, colorScheme] of [
  [360, "light"],
  [1280, "dark"],
] as const) {
  test(`what a customer looks for leads to the property and back by keyboard, at ${width}px`, async ({ page }) => {
    const sent = await serve(page);
    await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.goto(`/clientes/${bia.id}`);
    const region = (name: string) => page.getByRole("region", { name, exact: true });
    const sheet = page.getByRole("dialog", { name: "O que procura" });
    const matching = region("Imóveis que combinam");
    await expect(matching.getByText(/^Preencha o que o cliente procura/)).toBeVisible();

    await region("O que procura").getByRole("button", { name: "Preencher o que procura" }).press("Enter");
    await sheet.getByLabel("Preço até").fill("500000");
    await sheet.getByRole("button", { name: "Salvar", exact: true }).press("Enter");
    await expect(sheet.getByText("Escolha comprar ou alugar para usar o preço.")).toBeVisible();
    await expectAccessible(page, width);
    await sheet.getByRole("radio", { name: "Comprar" }).press("Space");
    await sheet.getByRole("combobox", { name: "Cidade" }).fill("Goiânia");
    await sheet.getByRole("combobox", { name: "Estado" }).fill("GO");
    await sheet.getByRole("textbox", { name: "Bairros" }).fill("Setor Bueno");
    await sheet.getByRole("textbox", { name: "Bairros" }).press("Enter");
    await sheet.getByRole("button", { name: "Tipos de imóvel" }).press("Enter");
    await sheet.getByRole("checkbox", { name: "Apartamento", exact: true }).press("Space");
    await sheet.getByLabel("Quartos").selectOption({ label: "2 ou mais" });
    await expectAccessible(page, width);
    await sheet.getByRole("button", { name: "Salvar", exact: true }).press("Enter");
    await expect(page.getByText("O que procura foi salvo.")).toBeVisible();
    await expect(sheet).toBeHidden();
    await expect(region("O que procura").getByText("Até R$ 500.000,00")).toBeVisible();
    const link = matching.getByRole("link", { name: longTitle });
    await expect(link).toBeVisible();
    await expect(matching.getByText("Bairro: Setor Bueno")).toBeVisible();
    await expectAccessible(page, width);
    expect(sent).toEqual([
      {
        version: null,
        search: {
          purpose: "sale",
          state: "GO",
          city: "Goiânia",
          districts: ["Setor Bueno"],
          categories: ["apartment"],
          bedrooms_from: 2,
          price_from_cents: null,
          price_to_cents: 50_000_000,
        },
      },
    ]);

    await link.press("Enter");
    await expect(page).toHaveURL(/\/imoveis\/imovel$/);
    await openAll(page);
    const looking = region("Quem procura um imóvel como este");
    await expect(looking.getByText("Quer 2 quartos ou mais")).toBeVisible();
    await expect(looking.getByText("Pode pagar até R$ 500.000,00")).toBeVisible();
    await expectAccessible(page, width);
    await looking.getByRole("link", { name: bia.name }).press("Enter");
    await expect(page).toHaveURL(new RegExp(`/clientes/${bia.id}$`));
  });
}
