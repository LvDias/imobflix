import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expectNothingLost, largeText } from "./large-text";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];
type Offer = Schemas["CatalogueOfferDto"];
type SentRequest = Schemas["SentAddressRequestDto"];

const id = (index: number) => `0193e0a0-0000-7000-8000-c${String(index).padStart(11, "0")}`;
const captor = { professional_name: "Ana Exemplo", creci: { number: "00000", state: "GO", is_company: false } };
const picture = `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="640" height="480"><rect width="640" height="480" fill="#7aa"/></svg>')}`;
const photo = (caption: string | null = null) => ({ caption, images: [{ url: picture, width: 640, height: 480 }] });
const street = "Rua Inventada dos Exemplos, 123";

const offer = (index: number, more: Partial<Offer> = {}): Offer => ({
  id: id(index),
  code: `IM-${String(index).padStart(4, "0")}`,
  title: "Apartamento de 3 quartos com varanda e vista para o parque, Setor Inventado",
  category: "apartment",
  state: "GO",
  city: "Goiânia",
  district: "Setor Inventado",
  is_reserved: index === 2,
  price_cents: 65_000_000,
  area_unit: "square_meter",
  private_area: "120",
  bedrooms: 3,
  parking_spaces: 2,
  captor,
  cover: photo("Sala com varanda"),
  accepts_financing: true,
  accepts_exchange: true,
  captor_cities: ["Goiânia", "Trindade"],
  condominium_fee_cents: 48_000,
  property_tax: { amount_cents: 120_000, period: "yearly" },
  description: "Apartamento claro, com sol da manhã e cozinha nova.",
  holds: [],
  is_mine: false,
  offered_on: "2026-12-20",
  photos: [photo("Sala com varanda"), photo(), photo("Cozinha")],
  request: null,
  ...more,
});

const sentRequest = (more: Partial<SentRequest> = {}): SentRequest => ({
  id: id(900),
  code: "IM-0001",
  reason: "visit",
  status: "open",
  asked_at: "2026-12-27T15:00:00Z",
  expires_at: "2099-01-03T15:00:00Z",
  opened_on: [],
  offer_id: id(1),
  captor,
  version: 1,
  ...more,
});

const open: Schemas["CatalogueParticipationDto"] = {
  is_open: true,
  is_blocked: false,
  missing: [],
  rules_version: 1,
  accepted_rules_version: 1,
  has_offers: false,
  partner_whatsapp: "+5562999990000",
  version: 1,
};

type Start = { isOn?: boolean; participation?: Partial<typeof open>; request?: SentRequest };

async function serve(page: Page, { isOn = true, participation: given, request: givenRequest }: Start = {}) {
  let participation = { ...open, ...given };
  let request: SentRequest | null = givenRequest ?? null;
  const asked: string[] = [];
  await page.route("**/api/me", (route) =>
    route.fulfill({
      json: {
        data: {
          ...owner,
          properties_enabled: true,
          catalogue_enabled: isOn,
          workspace: { ...owner.workspace, permissions: [...(owner.workspace?.permissions ?? []), "property:read", "property:write"] },
        },
      },
    }),
  );
  await page.route("**/api/properties/*-notices?*", (route) =>
    route.fulfill({ json: { data: [], meta: { page: 1, per_page: 5, total: 0 } } }),
  );
  await page.route("**/api/catalogue/**", (route) => {
    const { pathname, searchParams } = new URL(route.request().url());
    const method = route.request().method();
    const path = pathname.replace("/api/catalogue", "");
    const say = (data: unknown, status = 200) => route.fulfill({ status, json: { data } });
    asked.push(`${method} ${path}`);
    if (path === "/participation") {
      if (method === "PUT") participation = { ...open, partner_whatsapp: route.request().postDataJSON().partner_whatsapp };
      return say(participation);
    }
    if (path === "/notices") return say({ lines: [], offers_to_confirm: 0, waiting_requests: 2 });
    if (path === "/places") {
      const hasCity = searchParams.has("city");
      const cities = ["Goiânia", "Trindade"].map((name) => ({ name, state: "GO" }));
      return say({
        cities,
        first_city: cities[0],
        categories: hasCity ? ["apartment", "house"] : [],
        districts: hasCity ? ["Setor Inventado"] : [],
      });
    }
    if (path === "/offers") {
      const data = Array.from({ length: 12 }, (_, index) => offer(index + 1));
      return route.fulfill({ json: { data, meta: { page: Number(searchParams.get("page")), per_page: 12, total: 34, has_more: false } } });
    }
    if (path === `/offers/${id(1)}`) return say(offer(1, { request }));
    if (path.endsWith("/withdraw")) return say((request = sentRequest({ status: "withdrawn", version: 2 })));
    if (path === `/offers/${id(1)}/requests`) return say((request = sentRequest()), 201);
    if (path.endsWith("/address")) {
      return say({
        released_until: "2099-01-26",
        street: "Rua Inventada dos Exemplos",
        street_number: "123",
        unit: "804",
        condominium_name: "Residencial Inventado",
        district: "Setor Inventado",
        city: "Goiânia",
        state: "GO",
        zip_code: "74000000",
      });
    }
    return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } });
  });
  return asked;
}

const main = (page: Page) => page.getByRole("main");
const heading = (page: Page, level: number, name: string) => main(page).getByRole("heading", { level, name });
const released = sentRequest({ status: "released", released_until: "2099-01-26", captor_whatsapp: "+5562999991111", version: 2 });

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test.describe(`${width}px ${colorScheme}`, () => {
      test.beforeEach(async ({ page }) => {
        await page.setViewportSize({ width, height: 800 });
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      });

      test("the first time, with the rules, opens the list", async ({ page }) => {
        await serve(page, { participation: { is_open: false, accepted_rules_version: null, partner_whatsapp: null, version: 0 } });
        await page.goto("/imoveis/catalogo");
        await expect(heading(page, 2, "Entre no catálogo")).toBeVisible();
        await expectAccessible(page, width);
        await main(page).getByLabel("WhatsApp para parceiros").fill("62999990000");
        await main(page).getByRole("button", { name: "Entrar no catálogo" }).click();
        await expect(main(page).getByText("Marque para continuar.")).toBeVisible();
        await expectAccessible(page, width);
        await main(page).getByRole("checkbox").press("Space");
        await main(page).getByRole("button", { name: "Entrar no catálogo" }).press("Enter");
        await expect(heading(page, 2, "Catálogo")).toBeFocused();
        await expect(main(page).getByRole("link", { name: /^Apartamento de 3 quartos/ })).toHaveCount(12);
      });

      test("finds a property with the keyboard, asks for its address, and is back to the list as it was", async ({ page }) => {
        const asked = await serve(page);
        await page.goto("/imoveis/catalogo");
        const cards = main(page).getByRole("link", { name: /^Apartamento de 3 quartos/ });
        await expect(cards).toHaveCount(12);
        await expect(page).toHaveTitle("Catálogo · Imobflix");
        await expectAccessible(page, width);
        for (const link of await main(page).getByRole("navigation", { name: "Partes do catálogo" }).getByRole("link").all()) {
          expect((await link.boundingBox())!.height).toBeGreaterThanOrEqual(44);
        }

        await main(page).getByRole("button", { name: "Filtros" }).press("Enter");
        const sheet = page.getByRole("dialog", { name: "Filtros" });
        await sheet.getByLabel("Vagas").selectOption("2");
        await expectAccessible(page, width);
        await sheet.getByRole("button", { name: "Ver resultados" }).click();
        await expect(page).toHaveURL(/\/imoveis\/catalogo\?vagas=2$/);
        await expect(main(page).getByRole("button", { name: "Filtros (1)" })).toBeFocused();

        await cards.first().press("Enter");
        await expect(heading(page, 1, offer(1).title)).toBeFocused();
        await expect(page).toHaveTitle("Imóvel do catálogo · Imobflix");
        await expectAccessible(page, width);

        await main(page).getByRole("button", { name: "Pedir endereço" }).press("Enter");
        const form = page.getByRole("dialog", { name: "Pedir endereço" });
        await expectAccessible(page, width);
        await form.getByRole("radio", { name: "Quero marcar uma visita" }).press("Space");
        await form.getByRole("button", { name: "Enviar pedido" }).press("Enter");
        await expect(heading(page, 2, "Endereço completo")).toBeFocused();
        await expect(main(page).getByText(/^Pedido enviado em 27\/12\/2026/)).toBeVisible();
        await expectAccessible(page, width);

        const lists = asked.filter((each) => each === "GET /offers").length;
        await main(page).getByRole("link", { name: "Catálogo", exact: true }).click();
        await expect(page).toHaveURL(/\?vagas=2$/);
        await expect(cards).toHaveCount(12);
        // Each reading of the list is one of the 40 of the day.
        expect(asked.filter((each) => each === "GET /offers")).toHaveLength(lists);
      });

      test("the released address is only on the screen, and leaves with the page", async ({ page }) => {
        const asked = await serve(page, { request: released });
        await page.goto("/imoveis/catalogo");
        await main(page).getByRole("link", { name: /^Apartamento de 3 quartos/ }).first().click();
        const url = `/imoveis/catalogo/${id(1)}`;
        await expect(page).toHaveURL(new RegExp(`${url}$`));
        await expect(main(page).getByText(street)).toHaveCount(0);
        expect(asked.some((each) => each.endsWith("/address"))).toBe(false);

        await main(page).getByRole("button", { name: "Ver endereço" }).press("Enter");
        await expect(main(page).getByText(street)).toBeVisible();
        await expect(main(page).locator("address")).toBeFocused();
        await expectAccessible(page, width);
        await expect(page).toHaveURL(new RegExp(`${url}$`));
        await expect(page).toHaveTitle("Imóvel do catálogo · Imobflix");
        const kept = await page.evaluate(() => JSON.stringify([window.history.state, { ...localStorage }, { ...sessionStorage }]));
        expect(kept).not.toContain("Rua Inventada");

        await page.goBack();
        await expect(heading(page, 2, "Catálogo")).toBeVisible();
        await expect(page.getByText(street)).toHaveCount(0);
        await page.goForward();
        await expect(main(page).getByRole("button", { name: "Ver endereço" })).toBeVisible();
        await expect(page.getByText(street)).toHaveCount(0);
      });

      test("a property that is not there says nothing of why", async ({ page }) => {
        await serve(page);
        await page.goto(`/imoveis/catalogo/${id(77)}`);
        await expect(main(page).getByText("Este imóvel não está no catálogo.")).toBeVisible();
        await expect(page).toHaveTitle("Imóvel do catálogo · Imobflix");
        await expectAccessible(page, width);
        const said = await main(page).innerText();
        await page.goto("/imoveis/catalogo/qualquer-coisa");
        await expect(main(page).getByText("Este imóvel não está no catálogo.")).toBeVisible();
        expect(await main(page).innerText()).toBe(said);
      });

      test("something missing in the profile closes the catalogue, with the way", async ({ page }) => {
        await serve(page, { participation: { is_open: false, missing: ["listed_creci"], has_offers: true } });
        await page.goto("/imoveis/catalogo");
        await expect(main(page).getByText("O CRECI do seu perfil não é o que conferimos.")).toBeVisible();
        await expectAccessible(page, width);
      });
    });
  }
}

test("with the switch off there is no page and no request", async ({ page }) => {
  const asked = await serve(page, { isOn: false });
  await page.goto("/imoveis/catalogo");
  await expect(heading(page, 1, "Página não encontrada")).toBeVisible();
  await expect(page.getByRole("link", { name: "Catálogo" })).toHaveCount(0);
  expect(asked).toEqual([]);
});

test.describe("text at 200%", () => {
  test("the list, its filters and the property lose nothing", async ({ page }) => {
    await largeText(page);
    await serve(page, { request: released });
    await page.goto("/imoveis/catalogo");
    await expect(main(page).getByRole("link", { name: /^Apartamento de 3 quartos/ })).toHaveCount(12);
    await expectNothingLost(page);
    await main(page).getByRole("button", { name: "Filtros" }).click();
    const sheet = page.getByRole("dialog", { name: "Filtros" });
    await expect(sheet).toBeVisible();
    await expectNothingLost(page, sheet.getByRole("button", { name: "Ver resultados" }));
    await page.goto(`/imoveis/catalogo/${id(1)}`);
    await main(page).getByRole("button", { name: "Ver endereço" }).click();
    await expect(main(page).getByText(street)).toBeVisible();
    await expectNothingLost(page);
  });

  test("the first time loses nothing", async ({ page }) => {
    await largeText(page);
    await serve(page, { participation: { is_open: false, accepted_rules_version: null, partner_whatsapp: null, version: 0 } });
    await page.goto("/imoveis/catalogo");
    await expect(heading(page, 2, "Entre no catálogo")).toBeVisible();
    await expectNothingLost(page, main(page).getByRole("button", { name: "Entrar no catálogo" }));
  });
});
