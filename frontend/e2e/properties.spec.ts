import type { Locator, Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expectInReach, expectNothingLost, largeText, settled } from "./large-text";
import { expectInPlace, expectWholeMenu, middleSizes } from "./middle-sizes";
import { openAll } from "./record-rows";
import { expect, owner, test } from "./test";
import { isUncovered } from "./uncovered";

type Schemas = components["schemas"];
type Summary = Schemas["PropertySummaryDto"];

const permissions = [...(owner.workspace?.permissions ?? []), "property:read", "property:write", "property:manage"];
const id = (index: number) => `0193e0a0-0000-7000-8000-f${String(index).padStart(11, "0")}`;

const summary = (index: number, more: Partial<Summary> = {}): Summary => ({
  id: id(index),
  code: `IM-${String(index).padStart(4, "0")}`,
  status: "available",
  title: "Apartamento de 3 quartos com varanda e vista para o parque, Setor Bueno",
  purpose: "sale",
  category: "apartment",
  state: "GO",
  city: "Goiânia",
  district: "Setor Bueno",
  sale_price_cents: 65_000_000,
  private_area: "82",
  total_area_unit: "square_meter",
  bedrooms: 3,
  parking_spaces: 2,
  updated_at: "2026-12-20T15:00:00Z",
  is_new_arrival: false,
  ...more,
});

const rows: Summary[] = [
  summary(1),
  summary(2, {
    title: "Casa em condomínio, Residencial Inventado das Palmeiras Altas",
    category: "condominium_house",
    status: "reserved",
    purpose: "sale_and_rent",
    sale_price_cents: 99_999_999_999,
    rent_cents: 1_250_000,
    monthly_total_cents: 1_480_050,
  }),
  summary(3, { title: "Fazenda, Zona Rural", category: "farm", sale_price_cents: null, total_area: "1250.5", total_area_unit: "hectare", bedrooms: null }),
  summary(4, { status: "sold" }),
  summary(5, { status: "off_market" }),
];

const record: Schemas["PropertyDto"] = {
  ...summary(1),
  version: 1,
  title_is_manual: false,
  automatic_title: "Apartamento de 3 quartos, Setor Bueno",
  purpose: "sale_and_rent",
  rent_cents: 250_000,
  monthly_total_cents: 308_000,
  accepts_financing: true,
  guarantees: ["deposit", "investment_fund_shares"],
  available_from: "2027-01-10",
  condominium_fee_cents: 48_000,
  property_tax_cents: 120_000,
  property_tax_period: "yearly",
  floor: 0,
  zip_code: "74000000",
  street: "Rua Inventada das Palmeiras Imperiais",
  number: "10",
  reference_points: ["A 200 m do parque"],
  description: null,
  private_notes: "Combinar a visita antes.",
  missing: ["description"],
  can_manage: true,
  has_price_history: true,
  created_at: "2026-12-01T15:00:00Z",
};
const picture = `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="640" height="480"><rect width="640" height="480" fill="#7aa"/></svg>')}`;
const photo = (n: number, status: "ready" | "failed" | "preparing", caption: string | null = null) => ({
  id: `0193e0a0-0000-7000-8000-00000000f0${String(n).padStart(2, "0")}`,
  status,
  caption,
  is_cover: n === 2,
  created_at: "2026-12-20T15:00:00Z",
  versions: status === "ready" ? [{ width: 640, height: 480, url: picture }] : [],
});
const photos = [photo(1, "failed"), photo(2, "ready", "Sala com varanda e vista para o parque"), photo(3, "preparing"), photo(4, "ready")];
const by = { changed_by: { name: "Ana Exemplo" } };
const priceChange = { kind: "sale", from_cents: 65_000_000, to_cents: 63_000_000 };

async function serve(page: Page, more: { list?: Summary[]; enabled?: boolean } = {}) {
  const { list = rows, enabled = true } = more;
  const sent: unknown[] = [];
  const asked: URL[] = [];
  await page.route("**/api/me", (route) =>
    route.fulfill({
      json: { data: { ...owner, properties_enabled: enabled, can_register_properties: enabled, workspace: { ...owner.workspace, permissions } } },
    }),
  );
  await page.route("**/api/properties**", (route) => {
    const request = route.request();
    asked.push(new URL(request.url()));
    if (request.method() === "GET") {
      const isArrival = new URL(request.url()).searchParams.has("arrival");
      const data = isArrival ? list.filter(({ is_new_arrival }) => is_new_arrival) : list;
      return route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length } } });
    }
    sent.push(request.postDataJSON());
    return route.fulfill({
      status: 422,
      json: { error: { code: "validation_error", field: "district", message: "Informe o bairro." } },
    });
  });
  // Not the list of properties: Início asks for both, and each test answers only its own.
  await page.route("**/api/properties/*-notices?*", (route) =>
    route.fulfill({ json: { data: [], meta: { page: 1, per_page: 5, total: 0 } } }),
  );
  await page.route("**/api/properties/side-requests?*", (route) =>
    route.fulfill({ json: { data: [], meta: { page: 1, per_page: 1, total: 0 } } }),
  );
  await page.route("**/api/properties/places", (route) =>
    route.fulfill({ json: { data: [{ state: "GO", city: "Goiânia", districts: ["Centro", "Setor Bueno"] }] } }),
  );
  const answers: Record<string, unknown> = {
    "": { data: record },
    "/photos": { data: photos, meta: { version: 3, photos_waiting: null } },
    "/arrival": { data: null },
    "/history": {
      data: [
        { kind: "price_changed", price: priceChange, changed_at: "2026-12-20T15:00:00Z", ...by },
        { kind: "updated", sections: ["location"], changed_at: "2026-12-10T15:00:00Z", changed_by: null },
        { kind: "registered", changed_at: "2026-12-01T15:00:00Z", ...by },
      ],
      meta: { page: 1, per_page: 20, total: 40 },
    },
    "/owners": {
      data: {
        property_version: 1,
        owners: [{ contact_id: "bia", name: "Bia Exemplo", whatsapp: "+5562999990000", is_removed: false }],
      },
    },
    "/registry-number": { data: { property_version: 1, masked: null } },
    "/documents": { data: [] },
    "/authorizations": { data: [] },
    "/rentals": { data: [], meta: { page: 1, per_page: 20, total: 0 }, can_register: true },
    "/rentals/situation": { data: { is_rented: false } },
    "/authorizations/situation": { data: [{ purpose: "sale", standing: null }] },
    "/price-changes": {
      data: [{ ...priceChange, changed_at: "2026-12-20T15:00:00Z", ...by }],
      meta: { page: 1, per_page: 20, total: 1 },
    },
  };
  await page.route(new RegExp(`/api/properties/${id(1)}(/|$)`), (route) => {
    const path = new URL(route.request().url()).pathname.split(id(1))[1] ?? "";
    return route.fulfill({ json: answers[path] });
  });
  await page.route("**/api/properties/removed?*", (route) =>
    route.fulfill({
      json: {
        data: list.map(({ id, code, title, district, city }, index) => ({
          ...{ id, code, title, district, city, removed_at: "2026-12-20T15:00:00Z" },
          removed_by: index === 0 ? null : { name: "Ana Exemplo de Nome Bastante Comprido" },
        })),
        meta: { page: 1, per_page: 20, total: list.length * 10 },
      },
    }),
  );
  await page.route("**/api/properties/matches", (route) =>
    route.fulfill({
      json: { data: [{ id: id(2), code: "IM-0002", title: "Casa, Setor Bueno", district: "Setor Bueno", reason: "address" }] },
    }),
  );
  return { sent, asked };
}

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
  await expect(page.locator("html")).toHaveClass(new RegExp(colorScheme));
}

const main = (page: Page) => page.getByRole("main");
const sheet = (page: Page, name: string) => page.getByRole("dialog", { name });
const step = (form: Locator, name: string) => form.getByRole("heading", { level: 3, name, exact: true });
async function fillPlace(form: Locator) {
  await form.getByLabel("Estado (UF)").fill("GO");
  // Neither is a suggestion: in Safari, Enter over an open suggestion goes to the list, and not to the form.
  await form.getByLabel("Cidade").fill("Cidade Inventada");
  await form.getByLabel("Bairro").fill("Vila Inventada");
}

for (const width of [320, 360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test.describe(`${width}px ${colorScheme}`, () => {
      test("the list and its filters have no axe violations", async ({ page }) => {
        await serve(page);
        await open(page, "/imoveis", width, colorScheme);
        await expect(main(page).getByRole("link", { name: /^Fazenda/ })).toBeVisible();
        await expectAccessible(page, width);
        await page.getByRole("button", { name: "Filtros" }).click();
        await expect(sheet(page, "Filtros")).toBeVisible();
        await expectAccessible(page, width);
      });

      test("what arrived from an agency, from Início to the last step", async ({ page }) => {
        const arrived = summary(1, { is_new_arrival: true });
        let reviewed_at: string | null = null;
        await serve(page, { list: [arrived, summary(2)] });
        await page.route(`**/api/properties/${id(1)}/arrival`, (route) =>
          route.fulfill({
            json: {
              data: {
                arrived_at: "2026-12-23T15:00:00Z",
                reviewed_at,
                authorization: "ended_with_departure",
                missing_files: ["authorization", "contract"],
                missing_files_count: 2,
                has_rental_without_party: true,
              },
            },
          }),
        );
        await page.route(`**/api/properties/${id(1)}/arrival/reviewed`, (route) => {
          reviewed_at = "2026-12-24T15:00:00Z";
          return route.fulfill({ status: 204 });
        });
        await page.route(`**/api/properties/${id(1)}/owners`, (route) =>
          route.fulfill({ json: { data: { property_version: 1, owners: [] } } }),
        );
        await page.route(`**/api/properties/${id(1)}/photos`, (route) =>
          route.fulfill({ json: { data: photos, meta: { version: 3, photos_waiting: { count: 3, reason: "no_space" } } } }),
        );
        await open(page, "/", width, colorScheme);
        const block = page.getByRole("region", { name: "Imóveis que chegaram (1)" });
        await expect(block).toBeVisible();
        await expectAccessible(page, width);
        await block.getByRole("link", { name: "Ver imóveis" }).press("Enter");
        await expect(page).toHaveURL(/\/imoveis\?chegada=pendentes$/);
        await expect(page.getByText("Chegou agora").filter({ visible: true })).toHaveCount(1);
        await expectAccessible(page, width);
        await main(page).getByRole("link", { name: arrived.title }).press("Enter");

        const card = page.getByRole("region", { name: "Este imóvel chegou de uma imobiliária" });
        // Six to check, and inside one of them the kinds of the two files that did not come.
        await expect(card.getByRole("listitem")).toHaveCount(8);
        const files = card.getByRole("listitem").filter({ hasText: /^2 arquivos não vieram\./ });
        await expect(files.getByRole("listitem")).toHaveText(["Autorização assinada", "Contrato de locação"]);
        // The closed row says that they are missing, and the open one, what to do.
        const photosRow = page.getByRole("button", { name: /^Fotos .*Faltam 3 fotos/ });
        await expect(photosRow).toBeVisible();
        await expectAccessible(page, width);
        await photosRow.press("Enter");
        await expect(page.getByText("Faltam 3 fotos deste imóvel. Libere espaço para recebê-las.")).toBeVisible();
        await expectAccessible(page, width);
        for (const name of ["Proprietários", "Autorização", "Locação"]) {
          await card.getByRole("button", { name: `Ir para ${name}` }).press("Enter");
          await expect(page.getByRole("heading", { level: 2, name: new RegExp(`^${name}`) })).toBeFocused();
        }
        await card.getByRole("button", { name: "Já conferi" }).press("Enter");
        await expect(card.getByRole("heading")).toBeFocused();
        await expect(card.getByRole("button")).toHaveCount(0);
        await expectAccessible(page, width);
      });

      test("the rentals to follow, on Início, have no axe violations", async ({ page }) => {
        await serve(page);
        await page.route("**/api/properties/rental-notices?*", (route) => {
          const row = { property_id: id(1), code: "IM-0001", title: record.title, rental_id: id(3), rental_version: 1 };
          return route.fulfill({
            json: {
              data: [
                { ...row, notice: { kind: "end", date: "2026-12-15", until: null, is_past: true } },
                { ...row, notice: { kind: "renewal", date: "2026-12-20", until: "2027-06-20", is_past: false } },
              ],
              meta: { page: 1, per_page: 5, total: 2 },
            },
          });
        });
        await open(page, "/", width, colorScheme);
        const block = page.getByRole("region", { name: "Locações para acompanhar (2)" });
        await expect(block.getByRole("listitem")).toHaveCount(2);
        await expectAccessible(page, width);
      });

      test("the authorizations about to end, on Início, have no axe violations", async ({ page }) => {
        await serve(page);
        await page.route("**/api/properties/authorization-notices?*", (route) => {
          const notice = { property_id: id(1), code: "IM-0001", title: record.title, purposes: ["sale", "rent"] };
          return route.fulfill({
            json: {
              data: [
                { ...notice, ends_on: "2026-12-20", has_ended: true, is_urgent: true },
                { ...notice, property_id: id(2), ends_on: "2026-12-28", has_ended: false, is_urgent: true },
              ],
              meta: { page: 1, per_page: 5, total: 2 },
            },
          });
        });
        await open(page, "/", width, colorScheme);
        const block = page.getByRole("region", { name: /^Autorizações vencendo ou vencidas/ });
        await expect(block.getByRole("listitem")).toHaveCount(2);
        await expectAccessible(page, width);
        await block.getByRole("link", { name: "Ver imóveis" }).press("Enter");
        await expect(page.getByRole("button", { name: "Filtros (1)" })).toBeVisible();
      });

      test("what a colleague of an agency reads has no axe violations", async ({ page }) => {
        await serve(page);
        const workspace = { ...owner.workspace, id: owner.workspace!.id, permissions: ["property:read", "property:write"], role: "broker" };
        const workspaces = [{ id: workspace.id, name: "Imobiliária Exemplo", kind: "agency", role: "broker" }];
        await page.route("**/api/me", (route) =>
          route.fulfill({ json: { data: { ...owner, properties_enabled: true, workspaces, workspace } } }),
        );
        const hidden = { street: undefined, number: undefined, zip_code: undefined, reference_points: undefined, private_notes: undefined };
        const captor = { name: "Caio Exemplo de Nome Bastante Comprido" };
        const listing = { belongs_to: "agency", captor, is_captor: false, sees_everything: false, can_edit: false, can_change_captor: false };
        const asked: string[] = [];
        await page.route(new RegExp(`/api/properties/${id(1)}(/|$)`), (route) => {
          const path = new URL(route.request().url()).pathname.split(id(1))[1] ?? "";
          asked.push(path);
          if (path === "/overview") return route.fulfill({ json: { data: { ...record, ...hidden, listing } } });
          return route.fulfill({ status: 404, json: { error: { code: "not_found", field: null, message: "Não encontrado" } } });
        });
        await open(page, `/imoveis/${id(1)}`, width, colorScheme);
        await openAll(page);
        await expect(page.getByRole("region", { name: "Localização" })).toContainText(`fale com ${captor.name}.`);
        await expect(page.getByRole("region", { name: "Captação" })).toContainText(captor.name);
        await expect(main(page)).not.toContainText("Rua Inventada");
        await expect(page.getByRole("button", { name: /^Editar|Mudar situação|Criar negócio/ })).toHaveCount(0);
        await expectAccessible(page, width);
        expect(new Set(asked)).toEqual(new Set(["/overview"]));
      });

      test("the empty list has no axe violations", async ({ page }) => {
        await serve(page, { list: [] });
        await open(page, "/imoveis", width, colorScheme);
        await expect(page.getByText("Nenhum imóvel ainda")).toBeVisible();
        await expectAccessible(page, width);
      });

      test("the record has no axe violations", async ({ page }) => {
        await serve(page);
        await open(page, `/imoveis/${id(1)}`, width, colorScheme);
        await page.getByRole("button", { name: "Falta 1 dado" }).click();
        await expect(page.getByRole("button", { name: /^Fotos 1 de 4 fotos com problema/ })).toBeVisible();
        await expect(page.getByRole("button", { name: "Editar Preços" })).toBeHidden();
        await expectAccessible(page, width);
        await openAll(page);
        await expect(page.getByText("Localização alterada")).toBeVisible();
        await expectAccessible(page, width);
        await page.getByRole("button", { name: "Ver histórico de preços" }).click();
        await expect(sheet(page, "Histórico de preços").getByRole("listitem")).toHaveCount(1);
        await expectAccessible(page, width);
      });

      for (const [section, field] of [
        ["Finalidade e título", "Título"],
        ["Preços", "Preço de venda"],
        ["Características", "Quartos"],
        ["Localização", "CEP"],
        ["Descrição", "Descrição"],
        ["Anotações internas", "Anotações internas"],
      ] as const) {
        test(`the form of ${section} has no axe violations`, async ({ page }) => {
          await serve(page);
          await open(page, `/imoveis/${id(1)}`, width, colorScheme);
          await openAll(page);
          await page.getByRole("button", { name: `Editar ${section}` }).click();
          const form = sheet(page, `Editar ${section}`);
          await expect(form.getByLabel(field, { exact: true })).toBeVisible();
          if (section === "Finalidade e título") await form.getByLabel("Categoria").selectOption("Fazenda");
          if (section === "Descrição") await form.getByLabel("Descrição").fill("Por R$ 650 mil");
          if (section === "Localização") {
            await form.getByLabel("Unidade").fill("302");
            await form.getByRole("button", { name: "Salvar" }).click();
            await expect(form.getByRole("group", { name: "Este imóvel já está cadastrado?" })).toBeFocused();
          }
          await expectAccessible(page, width);
        });
      }

      test("the photos, their caption and their removal have no axe violations", async ({ page }) => {
        await serve(page);
        await open(page, `/imoveis/${id(1)}`, width, colorScheme);
        await openAll(page);
        await expect(page.getByRole("img", { name: "Sala com varanda e vista para o parque" })).toBeVisible();
        await expect(page.getByText("Não foi possível preparar esta foto.")).toBeVisible();
        await expectAccessible(page, width);
        for (const position of [1, 2, 4]) await page.getByRole("button", { name: `Mais ações da foto ${position}` }).click();
        await expect(page.getByRole("button", { name: "Tornar capa foto 4" })).toBeVisible();
        await expectAccessible(page, width);
        await page.getByRole("button", { name: "Legenda da foto 2" }).click();
        await expect(sheet(page, "Legenda da foto 2").getByLabel("Legenda", { exact: true })).toBeVisible();
        await expectAccessible(page, width);
        await page.keyboard.press("Escape");
        await page.getByRole("button", { name: "Remover foto 1" }).click();
        await expect(page.getByRole("alertdialog", { name: "Remover esta foto?" })).toBeVisible();
        await expectAccessible(page, width);
      });

      test("the situation and the removal have no axe violations", async ({ page }) => {
        await serve(page);
        await open(page, `/imoveis/${id(1)}`, width, colorScheme);
        await page.getByRole("button", { name: "Mudar situação" }).click();
        await expect(sheet(page, "Mudar situação")).toBeVisible();
        await expectAccessible(page, width);
        await page.keyboard.press("Escape");
        await page.getByRole("button", { name: "Remover imóvel" }).click();
        await expect(page.getByRole("alertdialog", { name: "Remover IM-0001?" })).toBeVisible();
        await expectAccessible(page, width);
      });

      test("the removed ones have no axe violations", async ({ page }) => {
        await serve(page);
        await open(page, "/imoveis/removidos", width, colorScheme);
        await expect(page.getByRole("button", { name: "Restaurar IM-0003" })).toBeVisible();
        await expectAccessible(page, width);
      });

      test("the empty list of removed ones has no axe violations", async ({ page }) => {
        await serve(page, { list: [] });
        await open(page, "/imoveis/removidos", width, colorScheme);
        await expect(page.getByText("Nenhum imóvel removido")).toBeVisible();
        await expectAccessible(page, width);
      });

      test("the form has no axe violations, with every field and its errors", async ({ page }) => {
        await serve(page);
        await open(page, "/imoveis?novo=1", width, colorScheme);
        const form = sheet(page, "Cadastrar imóvel");
        await expect(form).toBeVisible();
        await expectAccessible(page, width);
        await form.getByRole("button", { name: "Continuar" }).click();
        await expect(form.getByText("Escolha a finalidade.")).toBeVisible();
        await expect(form.getByText("Escolha a categoria.")).toBeVisible();
        await expectAccessible(page, width);
        await form.getByRole("radio", { name: "Venda e locação" }).click();
        await form.getByRole("radio", { name: "Cobertura", exact: true }).click();
        await form.getByRole("button", { name: "Continuar" }).click();
        await expect(step(form, "Onde fica")).toBeFocused();
        await form.getByRole("button", { name: "Salvar" }).click();
        await expect(form.getByText("Informe o bairro.")).toBeVisible();
        await expectAccessible(page, width);
        await fillPlace(form);
        await form.getByRole("button", { name: "Continuar" }).click();
        await expect(step(form, "Preço (opcional)")).toBeFocused();
        await expectAccessible(page, width);
        await form.getByRole("button", { name: "Continuar" }).click();
        await expect(step(form, "Medidas e cômodos (opcional)")).toBeFocused();
        await form.getByRole("button", { name: "Um quarto a mais" }).click();
        await expect(form.getByLabel("Quartos")).toHaveValue("1");
        await expectAccessible(page, width);
        // Going back loses nothing.
        for (const title of ["Preço (opcional)", "Onde fica"]) {
          await form.getByRole("button", { name: "Voltar" }).press("Enter");
          await expect(step(form, title)).toBeFocused();
        }
        await expect(form.getByLabel("Bairro")).toHaveValue("Vila Inventada");
      });
    });
  }
}

for (const width of [320, 1280]) {
  test(`shows and filters by the captor in an agency, at ${width}px`, async ({ page }) => {
    const captor = { name: "Caio Exemplo de Nome Bastante Comprido" };
    const team = { belongs_to: "agency" as const, captor, is_captor: false, sees_everything: true, can_edit: false, can_change_captor: false };
    const { asked } = await serve(page, {
      list: [
        { ...rows[0], listing: team, may_be_repeated: true },
        { ...rows[1], listing: { ...team, belongs_to: "captor", is_captor: true }, may_be_repeated: false },
      ],
    });
    const workspace = { ...owner.workspace, id: owner.workspace!.id, permissions: [...permissions, "property:manage"], role: "admin" };
    const workspaces = [{ id: workspace.id, name: "Imobiliária Exemplo", kind: "agency", role: "admin" }];
    await page.route("**/api/me", (route) =>
      route.fulfill({ json: { data: { ...owner, properties_enabled: true, can_register_properties: false, workspaces, workspace } } }),
    );
    await page.route("**/api/properties/captors", (route) =>
      route.fulfill({ json: { data: [{ member_id: id(9), name: captor.name }] } }),
    );
    await open(page, "/imoveis", width, "light");
    await expect(main(page).getByText(`Captador: ${captor.name}`).filter({ visible: true })).toBeVisible();
    await expect(main(page).getByText("Pode ser repetido").filter({ visible: true })).toBeVisible();
    await expectAccessible(page, width);
    await page.getByRole("button", { name: "Filtros" }).click();
    const filters = sheet(page, "Filtros");
    await filters.getByLabel("De quem").selectOption("Dos corretores");
    await filters.getByLabel("Captador").selectOption(captor.name);
    await filters.getByLabel("Pode ser repetido").selectOption("Só os que podem ser repetidos");
    await expect.poll(() => asked.at(-1)?.searchParams.toString()).toContain("may_be_repeated=true");
    expect(asked.at(-1)?.searchParams.get("captor")).toBe(id(9));
    await expectAccessible(page, width);
  });

  test(`asks who the owner authorized when registering in an agency, at ${width}px`, async ({ page }) => {
    const { sent } = await serve(page);
    const workspace = { ...owner.workspace, id: owner.workspace!.id, permissions, role: "broker" };
    const workspaces = [{ id: workspace.id, name: "Imobiliária Exemplo", kind: "agency", role: "broker" }];
    await page.route("**/api/me", (route) =>
      route.fulfill({
        json: { data: { ...owner, properties_enabled: true, can_register_properties: true, workspaces, workspace } },
      }),
    );
    await open(page, "/imoveis?novo=1", width);
    const form = sheet(page, "Cadastrar imóvel");
    await form.getByRole("button", { name: "Continuar" }).click();
    await expect(form.getByText("Escolha para quem foi a autorização.")).toBeVisible();
    await expect(form.getByRole("radio", { name: /^Imobiliária/ })).toBeFocused();
    await expectAccessible(page, width);
    await page.keyboard.press("Space");
    await form.getByRole("radio", { name: "Venda", exact: true }).click();
    await form.getByRole("radio", { name: "Casa", exact: true }).click();
    await form.getByRole("button", { name: "Continuar" }).click();
    await fillPlace(form);
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect.poll(() => sent).toHaveLength(1);
    expect(sent[0]).toMatchObject({ belongs_to: "agency" });
  });
}

for (const [width, perLine] of [[320, 2], [360, 3], [1280, 3]] as const) {
  test(`no word is cut in the blocks of a new property, ${perLine} per line at ${width}px`, async ({ page }) => {
    await serve(page);
    await open(page, "/imoveis?novo=1", width);
    const blocks = sheet(page, "Cadastrar imóvel").locator("label").filter({ has: page.locator("input[type=radio]") });
    await expect(blocks).toHaveCount(20);
    const tops = await blocks.evaluateAll((all) => all.slice(3).map((block) => block.getBoundingClientRect().top));
    expect(tops.filter((top) => top === tops[0])).toHaveLength(perLine);
    const cut = await blocks.evaluateAll((all) =>
      all.flatMap((block) => {
        const text = [...block.childNodes].find((node) => node.nodeType === Node.TEXT_NODE)!;
        const { right } = block.getBoundingClientRect();
        return [...text.textContent!.matchAll(/\S+/g)].flatMap((word) => {
          const range = document.createRange();
          range.setStart(text, word.index);
          range.setEnd(text, word.index + word[0].length);
          const lines = range.getClientRects();
          return lines.length === 1 && lines[0].right <= right - 7 ? [] : [word[0]];
        });
      }),
    );
    expect(cut).toEqual([]);
  });
}

test("the state and the city are found and chosen with the finger, at 320px", async ({ browser, baseURL }) => {
  const context = await browser.newContext({ baseURL, hasTouch: true, viewport: { width: 320, height: 700 }, reducedMotion: "reduce" });
  const page = await context.newPage();
  await serve(page);
  await page.route("**/api/properties/places", (route) => route.fulfill({ json: { data: [] } }));
  const lists: string[] = [];
  page.on("request", (request) => {
    if (new URL(request.url()).host.includes("ibge")) lists.push(request.url());
  });
  await open(page, "/imoveis?novo=1", 320);
  const form = sheet(page, "Cadastrar imóvel");
  await form.getByRole("radio", { name: "Venda", exact: true }).tap();
  await form.getByRole("radio", { name: "Casa", exact: true }).tap();
  await form.getByRole("button", { name: "Continuar" }).tap();
  await expect(step(form, "Onde fica")).toBeFocused();
  const [state, city] = [form.getByLabel("Estado (UF)"), form.getByLabel("Cidade")];
  await city.tap();
  await city.pressSequentially("bom jesus");
  const option = form.getByRole("option", { name: "Bom Jesus PI", exact: true });
  await expect(option).toBeVisible();
  await expectAccessible(page, 320);
  await option.tap();
  await expect(city).toHaveValue("Bom Jesus");
  await expect(state).toHaveValue("PI");
  await state.tap();
  await form.getByRole("option", { name: "AC – Acre" }).tap();
  await expect(state).toHaveValue("AC");
  await expect(city).toHaveValue("Bom Jesus");
  await expect(form.getByText("Bom Jesus não é uma cidade do estado escolhido (AC). Confira a cidade ou o estado.").first()).toBeVisible();
  expect(lists).toEqual([]);
  await context.close();
});

test("fills the required fields with the keyboard and lands on the refused one", async ({ page }) => {
  const { sent } = await serve(page);
  await open(page, "/imoveis", 1280);
  await page.getByRole("button", { name: "Cadastrar imóvel" }).focus();
  await page.keyboard.press("Enter");
  const form = sheet(page, "Cadastrar imóvel");
  await form.getByRole("radio", { name: "Venda", exact: true }).focus();
  await page.keyboard.press("Space");
  await form.getByRole("radio", { name: "Apartamento" }).focus();
  await page.keyboard.press("Space");
  // By the arrows, through the blocks and from a group to the next.
  for (let step = 0; step < 5; step += 1) await page.keyboard.press("ArrowDown");
  await expect(form.getByRole("radio", { name: "Casa", exact: true })).toBeChecked();
  for (let step = 0; step < 3; step += 1) await page.keyboard.press("ArrowDown");
  await expect(form.getByRole("radio", { name: "Sala" })).toBeFocused();
  for (let step = 0; step < 3; step += 1) await page.keyboard.press("ArrowUp");
  await form.getByRole("button", { name: "Continuar" }).press("Enter");
  await expect(step(form, "Onde fica")).toBeFocused();
  await fillPlace(form);
  // Enter in a field only goes on. A new step takes it after a moment.
  await expect(form.getByRole("button", { name: "Continuar" })).toBeEnabled();
  await page.keyboard.press("Enter");
  await expect(step(form, "Preço (opcional)")).toBeFocused();
  expect(sent).toHaveLength(0);
  await form.getByRole("button", { name: "Salvar" }).press("Enter");
  await expect(form.getByText("Informe o bairro.")).toBeVisible();
  await expect(form.getByLabel("Bairro")).toBeFocused();
  expect(sent).toHaveLength(1);
  await form.getByRole("button", { name: "Fechar" }).click();
  await page.getByRole("button", { name: "Descartar" }).click();
  await expect(form).toBeHidden();
  await expect(page.getByRole("button", { name: "Cadastrar imóvel" })).toBeFocused();
});

test("never puts a CPF in the address nor in a request", async ({ page }) => {
  const { asked } = await serve(page);
  await open(page, "/imoveis", 1280);
  await expect(main(page).getByRole("link", { name: /^Fazenda/ })).toBeVisible();
  const before = asked.length;
  await page.getByRole("searchbox").fill("529.982.247-25");
  await expect(page.getByText("Aqui não dá para buscar por CPF ou CNPJ. Pelo código, digite IM-0042. Por preço, use os Filtros.")).toBeVisible();
  await expect(page).toHaveURL(/\/imoveis$/);
  expect(asked).toHaveLength(before);
});

test("does not exist while it is off", async ({ page }) => {
  const { asked } = await serve(page, { enabled: false });
  await open(page, "/imoveis", 1280);
  await expect(page.getByRole("heading", { level: 1, name: "Página não encontrada" })).toBeVisible();
  await expect(page).toHaveTitle(/^Página não encontrada/);
  await expect(page.getByRole("navigation", { name: "Principal" }).getByRole("link", { name: "Imóveis" })).toHaveCount(0);
  expect(asked).toEqual([]);
});

test("never puts the address in the title of the tab nor in the history", async ({ page }) => {
  await serve(page);
  await open(page, `/imoveis/${id(1)}`, 1280);
  await expect(page.getByText("Rua Inventada das Palmeiras Imperiais")).toHaveCount(1);
  await expect(page).toHaveTitle(/^Imóvel · /);
  await expect(page.getByRole("region", { name: "Histórico" })).not.toContainText("Rua Inventada");
});

test("opens the field that is missing, by keyboard, and comes back to it", async ({ page }) => {
  await serve(page);
  await open(page, `/imoveis/${id(1)}`, 360);
  await page.getByRole("button", { name: "Falta 1 dado" }).focus();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(sheet(page, "Editar Descrição").getByLabel("Descrição")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: "Descrição", exact: true })).toBeFocused();
});

for (const width of [320, 1280]) {
  test(`a row opens and closes by keyboard and by its whole width, and the address opens its block, at ${width}px`, async ({ page }) => {
    await serve(page);
    await open(page, `/imoveis/${id(1)}`, width);
    const prices = page.getByRole("button", { name: /^Preços/ });
    const edit = page.getByRole("button", { name: "Editar Preços" });
    await prices.press("Enter");
    await expect(edit).toBeVisible();
    await expect(prices).toBeFocused();
    await prices.press("Enter");
    await expect(edit).toBeHidden();
    // Over the title, which must not open it a second time.
    const title = (await page.getByRole("heading", { level: 2, name: "Preços" }).boundingBox())!;
    await page.mouse.click(title.x + 5, title.y + title.height / 2);
    await expect(edit).toBeVisible();

    await page.goto(`/imoveis/${id(1)}#localizacao`);
    await page.reload();
    await expect(page.getByRole("heading", { level: 2, name: "Localização" })).toBeFocused();
    await expect(page.getByRole("heading", { level: 2, name: "Localização" })).toBeInViewport();
    await expect(page.getByRole("button", { name: "Editar Localização" })).toBeVisible();
  });
}

test("a property without photos leads to where they are added, at 320px", async ({ page }) => {
  await serve(page);
  await page.route(`**/api/properties/${id(1)}/photos`, (route) =>
    route.fulfill({ json: { data: [], meta: { version: 1, photos_waiting: null } } }),
  );
  await open(page, `/imoveis/${id(1)}`, 320);
  await page.getByRole("button", { name: "Faltam 2 dados" }).press("Enter");
  await expectAccessible(page, 320);
  await page.getByRole("button", { name: "Fotos", exact: true }).press("Enter");
  const add = page.getByRole("button", { name: "Adicionar fotos" });
  await expect(add).toBeFocused();
  await expect(add).toBeInViewport();
});

test("the only city of the account comes filled, and closes without a question, at 320px", async ({ page }) => {
  await serve(page);
  await open(page, "/imoveis?novo=1", 320);
  const form = sheet(page, "Cadastrar imóvel");
  await expect(form.getByLabel("Cidade")).toHaveValue("Goiânia");
  await expect(form.getByLabel("Estado (UF)")).toHaveValue("GO");
  await expect(form.getByText("Etapa 1 de 4")).toBeVisible();
  await expectAccessible(page, 320);
  await form.getByRole("button", { name: "Cancelar" }).click();
  await expect(form).toBeHidden();
});

test("photos are sent, and the keyboard changes their order without losing the place", async ({ page }) => {
  await serve(page);
  let saved = [photo(2, "ready", "Sala"), photo(4, "ready", "Cozinha")];
  const album = () => ({ json: { data: saved, meta: { version: 3 } } });
  await page.route(new RegExp(`/api/properties/${id(1)}/photos`), (route) => {
    const request = route.request();
    if (request.method() === "PUT") {
      const { photo_ids } = request.postDataJSON() as { photo_ids: string[] };
      saved = photo_ids.map((one) => saved.find((photo) => photo.id === one)!);
    }
    if (request.method() !== "POST") return route.fulfill(album());
    const added = photo(10 + saved.length, "ready", `Foto nova ${saved.length}`);
    saved = [...saved, added];
    return route.fulfill({ status: 201, json: { data: added } });
  });
  await open(page, `/imoveis/${id(1)}`, 360);
  await openAll(page);
  // Until the photos load, there is no telling how many fit, and the button is off.
  await expect(page.getByRole("img", { name: "Sala" })).toBeAttached();
  const file = (name: string) => ({ name, mimeType: "image/jpeg", buffer: Buffer.from("foto") });
  await expect(page.getByRole("button", { name: "Adicionar fotos" })).toHaveAttribute("aria-disabled", "false");
  await page.locator('input[type="file"][multiple]').setInputFiles([file("1.jpg"), file("2.jpg")]);
  await expect(page.getByText("Envio terminado.")).toBeVisible();
  await expect(page.getByRole("listitem", { name: "Foto 4 de 4" }).getByRole("img", { name: "Foto nova 3" })).toBeVisible();

  await page.getByRole("button", { name: "Mais ações da foto 1" }).press("Enter");
  await page.getByRole("button", { name: "Depois foto 1" }).focus();
  for (const position of [2, 3]) {
    await page.keyboard.press("Enter");
    await expect(page.getByRole("button", { name: `Depois foto ${position}` })).toBeFocused();
  }
  await page.keyboard.press("Enter");
  const last = page.getByRole("listitem", { name: "Foto 4 de 4" });
  await expect(last).toBeFocused();
  await expect(last.getByRole("img", { name: "Sala" })).toBeVisible();
});

for (const width of [360, 1280]) {
  for (const isAround of [false, true]) {
    const where = isAround ? ", with the focus on the content around the button" : "";
    test(`photos that fail are summed up in view once, at the end, at ${width}px${where}`, async ({ page }) => {
      await serve(page);
      await page.route(new RegExp(`/api/properties/${id(1)}/photos`), (route) =>
        route.request().method() === "POST"
          ? route.fulfill({ status: 500, json: { error: { code: "internal", field: null, message: "Erro" } } })
          : route.fulfill({ json: { data: [photo(2, "ready", "Sala")], meta: { version: 3 } } }),
      );
      await page.addInitScript(() => {
        const real = Element.prototype.scrollIntoView;
        Element.prototype.scrollIntoView = function (options) {
          if (this.matches("[role=status]")) document.body.dataset.moves = `${document.body.dataset.moves ?? ""}|${this.textContent}`;
          real.call(this, options);
        };
      });
      await page.setViewportSize({ width, height: 640 });
      await page.goto(`/imoveis/${id(1)}`);
      await openAll(page);
      const button = page.getByRole("button", { name: "Adicionar fotos" });
      await expect(page.getByRole("img", { name: "Sala" })).toBeAttached();
      await button.evaluate((element) => element.scrollIntoView({ block: "end" }));
      const chooser = page.waitForEvent("filechooser");
      await button.click();
      if (isAround) await page.locator("#conteudo").evaluate((element) => element.focus({ preventScroll: true }));
      const focused = await page.evaluateHandle(() => document.activeElement);
      const files = ["1.jpg", "2.jpg", "3.jpg"].map((name) => ({ name, mimeType: "image/jpeg", buffer: Buffer.from("foto") }));
      await (await chooser).setFiles(files);
      const summary = page.getByRole("status").filter({ hasText: "Envio terminado. Confira se 3 fotos foram enviadas." });
      await expect(summary).toBeVisible();
      await expect.poll(() => isUncovered(summary)).toBe(true);
      await expect(page.locator("body")).toHaveAttribute("data-moves", "|Envio terminado. Confira se 3 fotos foram enviadas.");
      expect(await focused.evaluate((element) => element === document.activeElement)).toBe(true);
    });
  }
}

test("40 photos fit in 320 px", async ({ page }) => {
  await serve(page);
  const many = Array.from({ length: 40 }, (_, index) => photo(index + 1, "ready", index === 0 ? "a".repeat(120) : null));
  await page.route(new RegExp(`/api/properties/${id(1)}/photos$`), (route) =>
    route.fulfill({ json: { data: many, meta: { version: 3 } } }),
  );
  await open(page, `/imoveis/${id(1)}`, 320);
  await openAll(page);
  await expect(page.getByRole("listitem", { name: "Foto 40 de 40" })).toBeAttached();
  await expect(page.getByText(/^Já são 40 fotos neste imóvel/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Adicionar fotos" })).toHaveAttribute("aria-disabled", "true");
  await expectAccessible(page, 320);
});

for (const width of [320, 1280]) {
  for (const [what, data, shown] of [
    ["photos", photos, "Ver 4 fotos"],
    ["no photo", [], "Pôr fotos"],
  ] as const) {
    test(`what is above the rows comes with them, with ${what}, at ${width}px: "Abrir tudo" does not move`, async ({ page }) => {
      await serve(page);
      const waiting: (() => void)[] = [];
      await page.route(
        (url) => /\/(photos|situation)$/.test(url.pathname) || url.pathname === "/api/deals",
        async (route) => {
          await new Promise<void>((resolve) => waiting.push(resolve));
          if (route.request().url().endsWith("/photos")) {
            return route.fulfill({ json: { data, meta: { version: 3, photos_waiting: null } } });
          }
          return route.fallback();
        },
      );
      await open(page, `/imoveis/${id(1)}`, width);
      const button = page.getByRole("button", { name: /^(Abrir|Fechar) tudo$/ });
      await expect(page.getByRole("heading", { level: 1, name: record.title })).toBeVisible();
      await expect(button).toHaveCount(0);
      const tops = await page.evaluateHandle(() => {
        const seen = new Set<number>();
        let isDrawn = false;
        const look = () => {
          const button = [...document.querySelectorAll("button")].find(({ textContent }) => textContent === "Abrir tudo");
          // From the second frame: in the first one, Chromium still draws the header as if nothing came after it.
          if (button && isDrawn) seen.add(Math.round(button.getBoundingClientRect().top + window.scrollY));
          isDrawn = Boolean(button);
          requestAnimationFrame(look);
        };
        look();
        return seen;
      });
      for (const go of waiting) go();
      await expect(page.getByRole("button", { name: shown })).toBeVisible();
      await expect(page.getByText("Sem autorização em vigor para venda.")).toBeVisible();
      await expect(page.getByRole("button", { name: /^Histórico .+/ })).toBeVisible();
      await expect.poll(() => tops.evaluate((seen) => [...seen])).toHaveLength(1);
      await button.click();
      await expect(button).toHaveText("Fechar tudo");
    });
  }

  test(`photos that take longer than the wait come to their place, at ${width}px: "Abrir tudo" stays under the finger`, async ({ page }) => {
    await serve(page);
    let answer = () => {};
    const pressed = new Promise<void>((resolve) => (answer = resolve));
    await page.route(new RegExp(`/api/properties/${id(1)}/photos$`), async (route) => {
      await pressed;
      return route.fallback();
    });
    await open(page, `/imoveis/${id(1)}`, width);
    await expect(page.getByText("Sem autorização em vigor para venda.")).toBeVisible();
    const button = page.getByRole("button", { name: /^(Abrir|Fechar) tudo$/ });
    await button.hover();
    const before = await button.boundingBox();
    await page.mouse.down();
    answer();
    await expect(page.getByRole("button", { name: "Ver 4 fotos" })).toBeVisible();
    expect(await button.boundingBox()).toEqual(before);
    await page.mouse.up();
    await expect(button).toHaveText("Fechar tudo");
  });
}

for (const place of ["in sight", "left behind"]) {
  test(`a property refused with its page ${place}, and a sheet with text: everything goes, said once, at 320px`, async ({ page }) => {
    await serve(page);
    let status = 200;
    await page.route(new RegExp(`/api/properties/${id(1)}$`), (route) => {
      if (status === 200) return route.fallback();
      const code = status === 403 ? "forbidden" : "internal";
      return route.fulfill({ status, json: { error: { code, field: null, message: "Erro" } } });
    });
    const push = (url: string) =>
      page.evaluate((url) => (window as unknown as { next: { router: { push: (url: string) => void } } }).next.router.push(url), url);
    await open(page, `/imoveis/${id(1)}`, 320);
    await openAll(page);
    const shown = page.getByRole("heading", { level: 1, name: "Acesso não permitido" });
    await page.getByRole("button", { name: "Editar Descrição" }).click();
    await page.getByRole("dialog").getByLabel("Descrição").fill("Texto digitado");
    status = 403;
    if (place === "in sight") await page.evaluate(() => window.dispatchEvent(new Event("visibilitychange")));
    else {
      await push("/configuracoes/perfil");
      await expect(page).toHaveURL(/perfil$/);
      await page.goBack();
    }
    await expect(shown).toBeFocused();
    await expect(page.getByRole("dialog").filter({ visible: true })).toHaveCount(0);
    await expect(page.getByText("O que você digitou não foi salvo.")).toHaveCount(1);
    await expect(main(page)).not.toContainText(record.title);
    await expectAccessible(page, 320);
    status = 500;
    await page.evaluate(() => window.dispatchEvent(new Event("visibilitychange")));
    await page.waitForTimeout(500);
    await expect(main(page)).not.toContainText(record.title);
  });
}

for (const width of [320, 1280]) {
  for (const typed of [true, false]) {
    test(`somebody else becomes the captor with the page open, ${typed ? "and text typed" : "nothing typed"}, at ${width}px`, async ({ page }) => {
      await serve(page);
      const workspace = { ...owner.workspace, id: owner.workspace!.id, permissions: [...(owner.workspace?.permissions ?? []), "property:read", "property:write"], role: "broker" };
      const workspaces = [{ id: workspace.id, name: "Imobiliária Exemplo", kind: "agency", role: "broker" }];
      await page.route("**/api/me", (route) =>
        route.fulfill({ json: { data: { ...owner, properties_enabled: true, can_register_properties: true, workspaces, workspace } } }),
      );
      const hidden = { street: undefined, number: undefined, zip_code: undefined, reference_points: undefined, private_notes: undefined };
      const other = "Caio Exemplo de Nome Bastante Comprido";
      let isCaptor = true;
      await page.route(new RegExp(`/api/properties/${id(1)}(/|$)`), (route) => {
        const path = new URL(route.request().url()).pathname.split(id(1))[1] ?? "";
        const captor = { name: isCaptor ? "Ana Exemplo" : other };
        const listing = { belongs_to: "agency", captor, is_captor: isCaptor, sees_everything: isCaptor, can_edit: isCaptor, can_change_captor: false };
        if (path === "/overview") return route.fulfill({ json: { data: { ...record, ...hidden, listing } } });
        if (!isCaptor) return route.fulfill({ status: 404, json: { error: { code: "not_found", field: null, message: "Não encontrado" } } });
        return path === "" ? route.fulfill({ json: { data: { ...record, listing } } }) : route.fallback();
      });
      await open(page, `/imoveis/${id(1)}`, width);
      await openAll(page);
      const secrets = [record.street!, record.private_notes!, "Bia Exemplo"];
      for (const secret of secrets) await expect(main(page)).toContainText(secret);
      if (typed) {
        await page.getByRole("button", { name: "Editar Descrição" }).click();
        await sheet(page, "Editar Descrição").getByLabel("Descrição").fill("Texto digitado");
      }

      isCaptor = false;
      // As in the browser: it starts at the document and bubbles to the window.
      await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
      const notice = `Você não é mais o captador deste imóvel.${typed ? " O que você digitou não foi salvo." : ""}`;
      await expect(page.getByText(notice, { exact: true })).toBeInViewport({ ratio: 1 });
      await expect(page.getByText("Você não é mais o captador")).toHaveCount(1);
      await expect(page.getByText("O que você digitou não foi salvo.")).toHaveCount(typed ? 1 : 0);
      await expect(page.getByRole("dialog").filter({ visible: true })).toHaveCount(0);
      await expect(page.getByRole("heading", { level: 1, name: record.title })).toBeFocused();
      await expect(page.getByRole("region", { name: "Localização" })).toContainText(`fale com ${other}.`);
      await openAll(page);
      for (const secret of secrets) await expect(main(page)).not.toContainText(secret);
      await expect(page.getByRole("button", { name: /^Editar|Mudar situação/ })).toHaveCount(0);
      // Whoever sees the property may still sell it.
      await expect(page.getByRole("button", { name: "Criar negócio" }).first()).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

for (const width of [320, 360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the captor follows the deals of others, in the record and on Início, at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      const workspace = { ...owner.workspace, id: owner.workspace!.id, permissions: ["customer:read", "property:read", "property:write"], role: "broker" };
      const workspaces = [{ id: workspace.id, name: "Imobiliária Exemplo", kind: "agency", role: "broker" }];
      await page.route("**/api/me", (route) =>
        route.fulfill({ json: { data: { ...owner, properties_enabled: true, workspaces, workspace } } }),
      );
      const captor = { name: "Ana Exemplo" };
      const listing = { belongs_to: "agency", captor, following_captor_id: id(9), is_captor: true, sees_everything: true, can_edit: true, can_change_captor: false };
      const deals = [
        { stage: "documentation", since: "2026-12-23T15:00:00Z", customer_name: "Nomepróprioinventadobastantecomprido I." },
        { stage: "closed", since: "2026-12-20T15:00:00Z", customer_name: "Rui T." },
        { stage: "not_advanced", since: null, customer_name: null },
      ];
      await page.route(new RegExp(`/api/properties/${id(1)}(/overview)?$`), (route) =>
        route.fulfill({ json: { data: { ...record, listing } } }),
      );
      await page.route(new RegExp(`/api/properties/${id(1)}/followed-deals`), (route) =>
        route.fulfill({ json: { data: deals, meta: { page: 1, per_page: 20, total: 3 } } }),
      );
      await page.route("**/api/followed-deals", (route) =>
        route.fulfill({ json: { data: deals.map((deal) => ({ ...deal, property_id: id(1), code: record.code, title: record.title })) } }),
      );
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await open(page, "/", width);
      const block = page.getByRole("region", { name: "Seus imóveis em negociação" });
      await expect(block.getByRole("listitem")).toHaveCount(3);
      // After the work of the day.
      await expect(main(page).getByRole("heading", { level: 2 }).last()).toHaveText("Seus imóveis em negociação");
      await expectAccessible(page, width);
      await block.getByRole("link").first().click();
      await openAll(page);
      const section = page.getByRole("region", { name: "Negócios de outras pessoas" });
      await expect(section.getByRole("listitem")).toHaveCount(3);
      await expect(section.getByRole("listitem").nth(1)).toContainText("em 20/12/2026");
      await expect(section.getByRole("link")).toHaveCount(0);
      await expectAccessible(page, width);
    });
  }
}

test("the pages kept hidden behind a record never take its focus", async ({ page }) => {
  await serve(page);
  await page.route(new RegExp(`/api/properties/${id(2)}$`), (route) =>
    route.fulfill({ json: { data: { ...record, id: id(2), title: "Casa, Setor Bueno" } } }),
  );
  await page.route(new RegExp(`/api/properties/${id(2)}/(owners|registry-number)$`), (route) =>
    route.fulfill({ json: { data: { property_version: 1, owners: [], masked: null } } }),
  );
  await page.route(new RegExp(`/api/properties/${id(2)}/(documents|authorizations|authorizations/situation)$`), (route) =>
    route.fulfill({ json: { data: [] } }),
  );
  await page.route(new RegExp(`/api/properties/${id(2)}/rentals`), (route) =>
    route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 }, can_register: false } }),
  );
  await page.route(new RegExp(`/api/properties/${id(2)}/photos$`), (route) =>
    route.fulfill({ json: { data: [], meta: { version: 1 } } }),
  );
  await page.route(new RegExp(`/api/properties/${id(2)}/history`), (route) =>
    route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 } } }),
  );
  await open(page, "/imoveis", 360);
  await main(page).getByRole("link", { name: /^Apartamento/ }).first().click();
  await expect(page.getByRole("heading", { level: 1, name: /^Apartamento/ })).toBeFocused();
  await main(page).getByRole("link", { name: "Imóveis", exact: true }).click();
  await main(page).getByRole("link", { name: /^Casa/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Casa, Setor Bueno" })).toBeFocused();
  await page.getByRole("button", { name: "Pôr fotos" }).click();
  await expect(page.getByRole("button", { name: "Adicionar fotos" })).toBeFocused();

  await openAll(page);
  await page.getByRole("button", { name: "Editar Descrição" }).click();
  await sheet(page, "Editar Descrição").getByLabel("Descrição").fill("Sol da manhã.");
  await page.route(new RegExp(`/api/properties/${id(2)}$`), (route) =>
    route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } }),
  );
  await sheet(page, "Editar Descrição").getByRole("button", { name: "Salvar" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Não encontramos este imóvel" })).toBeFocused();
});

for (const width of [320, 360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the change of whose the property is, asked and answered, at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      const captor = { name: "Caio Exemplo de Nome Bastante Comprido" };
      const listing = { belongs_to: "agency" as const, captor, is_captor: false, sees_everything: true, can_edit: true, can_change_captor: true };
      const workspace = { ...owner.workspace, id: owner.workspace!.id, permissions, role: "admin" };
      const workspaces = [{ id: workspace.id, name: "Imobiliária Exemplo", kind: "agency", role: "admin" }];
      await page.route("**/api/me", (route) =>
        route.fulfill({ json: { data: { ...owner, properties_enabled: true, workspaces, workspace } } }),
      );
      const refusal = "Este imóvel não pode mudar de lado agora. Fale com o titular ou um administrador.";
      let request: Schemas["PropertySideRequestDto"] | undefined;
      const sent: string[] = [];
      await page.route(new RegExp(`/api/properties/${id(1)}(/overview)?$`), (route) =>
        route.fulfill({ json: { data: { ...record, listing } } }),
      );
      await page.route("**/api/properties/side-requests?**", (route) =>
        route.fulfill({ json: { data: request ? [request] : [], meta: { page: 1, per_page: 1, total: request ? 1 : 0 } } }),
      );
      await page.route(`**/api/properties/${id(1)}/side-requests**`, (route) => {
        sent.push(JSON.stringify(route.request().postDataJSON()));
        request = {
          id: id(90),
          property: { id: id(1), code: "IM-0001", title: record.title },
          belongs_to: "captor",
          captor,
          requested_by: captor,
          answered_by: null,
          status: "open",
          created_at: "2026-12-24T15:00:00Z",
          answered_at: null,
          can_answer: true,
          can_cancel: false,
        };
        return route.fulfill({ status: 201, json: { data: request } });
      });
      await page.route(`**/api/properties/${id(1)}/side-requests/${id(90)}/accept`, (route) =>
        route.fulfill({ status: 409, json: { error: { code: "refused", field: null, message: refusal } } }),
      );
      await open(page, `/imoveis/${id(1)}`, width, colorScheme);
      await openAll(page);
      const listed = page.getByRole("region", { name: "Captação" });
      const dialog = page.getByRole("alertdialog");
      const rule = `Só dá para passar o imóvel a ${captor.name} se ${captor.name} trouxe os proprietários`;

      await listed.getByRole("button", { name: /^Pedir mudança/ }).press("Enter");
      await expect(dialog).toContainText(rule);
      await expectAccessible(page, width);
      await dialog.getByRole("button", { name: "Enviar pedido" }).press("Enter");
      await expect(listed.getByRole("heading", { name: /^Pedido para passar o imóvel para Caio/ })).toBeFocused();
      expect(sent).toEqual(['{"belongs_to":"captor"}']);
      await expectAccessible(page, width);

      await listed.getByRole("button", { name: "Aceitar" }).press("Enter");
      await expect(dialog).toContainText(rule);
      await expectAccessible(page, width);
      await dialog.getByRole("button", { name: "Aceitar pedido" }).press("Enter");
      await expect(listed.getByRole("alert")).toHaveText(refusal);
      await expect(listed.getByRole("alert").locator("xpath=ancestor::*[@tabindex='-1'][1]")).toBeFocused();
      await expectAccessible(page, width);

      // The answer comes while the question is still leaving, and the question does not take the focus back.
      await page.emulateMedia({ colorScheme, reducedMotion: "no-preference" });
      await listed.getByRole("button", { name: "Aceitar" }).press("Enter");
      await dialog.getByRole("button", { name: "Aceitar pedido" }).press("Enter");
      await expect(dialog).toHaveCount(0);
      await expect(listed.getByRole("alert")).toHaveText(refusal);
      await expect(listed.getByRole("alert").locator("xpath=ancestor::*[@tabindex='-1'][1]")).toBeFocused();
    });
  }
}

test.describe("with the text of the browser at 200%, at 320px", () => {
  test.beforeEach(async ({ page }) => {
    await largeText(page);
    await serve(page);
  });

  test("nothing of the list, its filters and the form is lost", async ({ page }) => {
    await open(page, "/imoveis", 320);
    await expect(main(page).getByRole("link", { name: /^Fazenda/ })).toBeVisible();
    await expect(page.getByText("Os vendidos, alugados e fora do mercado não aparecem aqui.")).toBeVisible();
    await expectNothingLost(page);
    await expectInReach(page.getByRole("button", { name: "Ver todos" }));
    await page.getByRole("button", { name: "Filtros" }).click();
    await expect(sheet(page, "Filtros")).toBeVisible();
    await expectNothingLost(page);
    await open(page, "/imoveis?novo=1", 320);
    const form = sheet(page, "Cadastrar imóvel");
    const next = form.getByRole("button", { name: "Continuar" });
    await next.click();
    await expect(form.getByText("Escolha a finalidade.")).toBeVisible();
    await expectNothingLost(page, next);
    await form.getByRole("radio", { name: "Venda e locação" }).click();
    await form.getByRole("radio", { name: "Cobertura", exact: true }).click();
    await next.click();
    await fillPlace(form);
    for (const title of ["Onde fica", "Preço (opcional)"]) {
      await expect(step(form, title)).toBeVisible();
      await expectNothingLost(page, form.getByRole("button", { name: "Salvar" }));
      await expectNothingLost(page, next);
      await next.click();
    }
    await expect(step(form, "Medidas e cômodos (opcional)")).toBeFocused();
    await expectNothingLost(page, form.getByRole("button", { name: "Salvar" }));
  });

  test("nothing is lost when a photo is refused", async ({ page }) => {
    await open(page, `/imoveis/${id(1)}`, 320);
    await openAll(page);
    const add = page.getByRole("button", { name: "Adicionar fotos" });
    await expect(add).toHaveAttribute("aria-disabled", "false");
    const chooser = page.waitForEvent("filechooser");
    await add.click();
    const name = "foto_da_varanda_com_vista_para_o_parque_no_fim_da_tarde.HEIC";
    await (await chooser).setFiles({ name, mimeType: "image/heic", buffer: Buffer.from("HEIC") });
    await expect(page.getByRole("alert").filter({ hasText: `${name}: Fotos HEIC ainda não são aceitas.` })).toBeVisible();
    await expectNothingLost(page);
  });

  test("nothing of the record, its forms and its questions is lost", async ({ page }) => {
    await open(page, `/imoveis/${id(1)}`, 320);
    await expect(page.getByRole("button", { name: /^Fotos 1 de \d+ fotos? com problema/ })).toBeVisible();
    await expectNothingLost(page);
    await openAll(page);
    await expect(page.getByText("Não foi possível preparar esta foto.")).toBeVisible();
    await expect(page.getByText("Imóvel cadastrado")).toBeVisible();
    await expectNothingLost(page);
    const more = page.getByRole("button", { name: "Mais ações da foto 4" });
    await expectInReach(more);
    await more.click();
    await expect(page.getByRole("button", { name: "Tornar capa foto 4" })).toBeVisible();
    await expectNothingLost(page);
    for (const section of ["Preços", "Localização"]) {
      await page.getByRole("button", { name: `Editar ${section}` }).click();
      await expectNothingLost(page, sheet(page, `Editar ${section}`).getByRole("button", { name: "Salvar" }));
      await page.keyboard.press("Escape");
      await expect(sheet(page, `Editar ${section}`)).toBeHidden();
    }
    await page.getByRole("button", { name: "Remover imóvel" }).click();
    const question = page.getByRole("alertdialog", { name: "Remover IM-0001?" });
    await expect(question).toBeVisible();
    await expectNothingLost(page, question.getByRole("button", { name: /^Remover/ }));
  });

  test("the button that sends the property is whole, and its text has nothing of the door nor of the notes", async ({ page }) => {
    const creci = { number: null, state: null, type: null, status: null };
    await page.route("**/api/profile", (route) => route.fulfill({ json: { data: { public: { professional_name: null, creci } } } }));
    await open(page, `/imoveis/${id(1)}`, 320);
    const send = page.getByRole("link", { name: "Enviar no WhatsApp (abre em nova aba)" });
    await expect(send).toBeVisible();
    await settled(page);
    // Under the title, the situation and the price: at this size they fill the first screen, and one more is enough.
    const { height, y } = (await send.boundingBox())!;
    expect(height).toBeGreaterThanOrEqual(44);
    expect(y + height).toBeLessThanOrEqual(2 * page.viewportSize()!.height);
    await expectInReach(send);
    const address = new URL((await send.getAttribute("href"))!);
    expect(address.origin + address.pathname).toBe("https://wa.me/");
    const text = address.searchParams.get("text")!;
    expect(text).toContain(`Código ${record.code}.`);
    for (const kept of [record.street!, record.reference_points[0], record.private_notes!]) expect(text).not.toContain(kept);
    await expect(send).toHaveAccessibleDescription(/O texto vai sem o seu CRECI.* Sem autorização em vigor para venda\./);
    await expectNothingLost(page);
  });

  test("nothing of the removed ones is lost", async ({ page }) => {
    await open(page, "/imoveis/removidos", 320);
    await expect(page.getByRole("button", { name: "Restaurar IM-0003" })).toBeVisible();
    await expectNothingLost(page);
  });

  const captor = { name: "Caio Exemplo de Nome Bastante Comprido" };
  const nobodys: Schemas["PropertyListingDto"] = {
    belongs_to: "agency",
    captor,
    is_captor: false,
    sees_everything: false,
    can_edit: false,
    can_change_captor: false,
  };
  async function inAgency(page: Page, role: Schemas["RoleDto"], listing: Schemas["PropertyListingDto"]) {
    const allowed = role === "broker" ? ["customer:read", "property:read", "property:write"] : permissions;
    const workspace = { ...owner.workspace, id: owner.workspace!.id, permissions: allowed, role };
    const workspaces = [{ id: workspace.id, name: "Imobiliária Exemplo", kind: "agency", role }];
    await page.route("**/api/me", (route) =>
      route.fulfill({ json: { data: { ...owner, properties_enabled: true, workspaces, workspace } } }),
    );
    await page.route(new RegExp(`/api/properties/${id(1)}(/overview)?$`), (route) =>
      route.fulfill({ json: { data: { ...record, listing } } }),
    );
  }

  test("nothing of what a colleague and the captor read in an agency is lost", async ({ page }) => {
    await inAgency(page, "broker", nobodys);
    await open(page, `/imoveis/${id(1)}`, 320);
    await openAll(page);
    await expect(page.getByRole("region", { name: "Localização" })).toContainText(`fale com ${captor.name}.`);
    await expectNothingLost(page);

    await inAgency(page, "broker", { ...nobodys, following_captor_id: id(9), is_captor: true, sees_everything: true, can_edit: true });
    await page.route(new RegExp(`/api/properties/${id(1)}/followed-deals`), (route) =>
      route.fulfill({
        json: {
          data: [
            { stage: "documentation", since: "2026-12-23T15:00:00Z", customer_name: "Nomepróprioinventadobastantecomprido I." },
            { stage: "not_advanced", since: null, customer_name: null },
          ],
          meta: { page: 1, per_page: 20, total: 2 },
        },
      }),
    );
    await page.reload();
    await openAll(page);
    await expect(page.getByRole("region", { name: "Negócios de outras pessoas" }).getByRole("listitem")).toHaveCount(2);
    await expectNothingLost(page);
  });

  test("nothing of the change of captor and of whose the property is, is lost", async ({ page }) => {
    await inAgency(page, "admin", { ...nobodys, sees_everything: true, can_edit: true, can_change_captor: true });
    await page.route("**/api/members?*", (route) =>
      route.fulfill({
        json: {
          data: [{ id: id(9), name: captor.name, is_current_user: false, email: null, role: "broker", finance_granted: false }],
          meta: { page: 1, per_page: 100, total: 1 },
        },
      }),
    );
    let requests: Schemas["PropertySideRequestDto"][] = [];
    await page.route("**/api/properties/side-requests?*", (route) =>
      route.fulfill({ json: { data: requests, meta: { page: 1, per_page: 1, total: requests.length } } }),
    );
    await open(page, `/imoveis/${id(1)}`, 320);
    await openAll(page);
    const section = page.getByRole("region", { name: "Captação" });
    const question = page.getByRole("alertdialog");
    await section.getByRole("button", { name: "Trocar captador" }).click();
    await expect(sheet(page, "Trocar captador").getByRole("radio", { name: captor.name })).toBeVisible();
    await expectNothingLost(page, sheet(page, "Trocar captador").getByRole("button", { name: "Salvar" }));
    await page.keyboard.press("Escape");
    await expect(sheet(page, "Trocar captador")).toHaveCount(0);
    await section.getByRole("button", { name: /^Pedir mudança/ }).click();
    await expect(question).toBeVisible();
    await expectNothingLost(page, question.getByRole("button", { name: "Enviar pedido" }));

    requests = [
      {
        id: id(90),
        property: { id: id(1), code: "IM-0001", title: record.title },
        belongs_to: "captor",
        captor,
        requested_by: captor,
        status: "open",
        created_at: "2026-12-24T15:00:00Z",
        can_answer: true,
        can_cancel: false,
      },
    ];
    await page.reload();
    await openAll(page);
    await expect(section.getByRole("button", { name: "Aceitar" })).toBeVisible();
    await expectNothingLost(page);
    await section.getByRole("button", { name: "Aceitar" }).click();
    await expect(question).toBeVisible();
    await expectNothingLost(page, question.getByRole("button", { name: "Aceitar pedido" }));
  });

  test("nothing of the property that arrived from an agency is lost", async ({ page }) => {
    await serve(page, { list: [summary(1, { is_new_arrival: true })] });
    const data: Schemas["PropertyArrivalDto"] = {
      arrived_at: "2026-12-23T15:00:00Z",
      reviewed_at: null,
      authorization: "ended_with_departure",
      missing_files: ["authorization", "contract"],
      missing_files_count: 2,
      has_rental_without_party: true,
    };
    await page.route(`**/api/properties/${id(1)}/arrival`, (route) => route.fulfill({ json: { data } }));
    await page.route(`**/api/properties/${id(1)}/photos`, (route) =>
      route.fulfill({ json: { data: photos, meta: { version: 3, photos_waiting: { count: 3, reason: "no_space" } } } }),
    );
    await open(page, "/", 320);
    await expect(page.getByRole("region", { name: "Imóveis que chegaram (1)" })).toBeVisible();
    await expectNothingLost(page);
    await open(page, "/imoveis?chegada=pendentes", 320);
    await expect(page.getByText("Chegou agora").filter({ visible: true })).toHaveCount(1);
    await expectNothingLost(page);
    await open(page, `/imoveis/${id(1)}`, 320);
    await openAll(page);
    await expect(page.getByRole("button", { name: "Já conferi" })).toBeVisible();
    await expect(page.getByText(/^Faltam 3 fotos deste imóvel\./)).toBeVisible();
    await expectNothingLost(page);
  });
});

for (const size of middleSizes) {
  test(`the list, a property and its form are in place at ${size.width}x${size.height}`, async ({ page }) => {
    await page.setViewportSize(size);
    await serve(page);
    await page.goto("/imoveis");
    await expect(main(page).getByRole("link", { name: /^Fazenda/ })).toBeVisible();
    await expectInPlace(page);
    await page.goto("/imoveis?novo=1");
    await expectInPlace(page, sheet(page, "Cadastrar imóvel").getByRole("button", { name: "Continuar" }));
    await page.goto(`/imoveis/${id(1)}`);
    await openAll(page);
    const photo = main(page).getByRole("listitem", { name: /^Foto 1 de/ });
    await expect(photo).toBeVisible();
    await expectInPlace(page);
    expect((await photo.boundingBox())!.width).toBeGreaterThan(200);
    await expectWholeMenu(page);
  });
}
