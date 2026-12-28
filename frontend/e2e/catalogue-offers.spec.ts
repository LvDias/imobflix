import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expectNothingLost, largeText } from "./large-text";
import { expect, owner, successStatus, test } from "./test";

type Schemas = components["schemas"];
type Row = Schemas["CatalogueDeskRowDto"];
type Draft = Schemas["CatalogueDeskDto"];

const picture = `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="640" height="480"><rect width="640" height="480" fill="#7aa"/></svg>')}`;
const path = "/imoveis/catalogo/meus";
const id = (index: number) => `0193e0a0-0000-7000-8000-c${String(index).padStart(11, "0")}`;
const checked = "Conferi os textos e as fotos: não têm nome, telefone nem endereço do proprietário, nem o condomínio, o bloco ou a unidade do imóvel.";
const partners = "A autorização assinada permite que outros corretores ofereçam este imóvel.";

const row = (index: number, more: Partial<Row> = {}): Row => ({
  property_id: id(index),
  code: `IM-${String(index).padStart(4, "0")}`,
  title: "Apartamento de 3 quartos com varanda e vista para o parque, Setor Inventado",
  cover: [{ url: picture, width: 320, height: 240 }],
  price_cents: 65_000_000,
  offer_id: id(500 + index),
  audience: "everyone",
  is_shown: true,
  is_reserved: false,
  is_on_site: false,
  reader_count: 0,
  holds: [],
  authorization_ends_on: "2099-12-31",
  restored_from: null,
  version: 3,
  ...more,
});

const bruno: Schemas["CatalogueBrokerDto"] = {
  professional_name: "Bruno Inventado",
  creci: { number: "11111", state: "GO", is_company: false },
};

const offered = [
  row(1),
  row(2, { audience: "chosen", reader_count: 3, is_reserved: true, is_on_site: true }),
  row(3, { is_shown: false, holds: ["no_authorization", "no_price", "not_checked"], price_cents: null }),
  row(4, { is_shown: false, holds: ["partners_not_confirmed"], title: "Casa, Jardim Inventado" }),
];
const free = row(8, { offer_id: null, audience: null, is_shown: false, holds: ["partners_not_confirmed", "not_checked"], version: 0 });

const draftOf = (given: Row): Draft => ({
  ...given,
  source_hash: "lido",
  automatic_title: given.title,
  copy_title: null,
  copy_description: "Apartamento claro, com sol da manhã.",
  property_description: "Apartamento claro, com sol da manhã.",
  photos: [1, 2].map((place) => ({
    photo_id: id(100 + place),
    is_chosen: true,
    caption: place === 1 ? "Sala com varanda" : null,
    images: [{ url: picture, width: 640, height: 480 }],
  })),
  readers: given.audience === "chosen" ? [bruno] : [],
  absent_readers: 0,
  has_askers: given.audience === "chosen",
  has_changed_text: false,
  new_photos: 0,
});

// Every private field has a mark, which the preview never shows.
const secret = "SEGREDO";
const property: Schemas["PropertyDto"] = {
  id: id(8),
  code: "IM-0008",
  version: 7,
  title: "Apartamento",
  automatic_title: "Apartamento",
  title_is_manual: false,
  status: "available",
  purpose: "sale",
  category: "apartment",
  state: "GO",
  city: "Goiânia",
  district: "Setor Inventado",
  street: secret,
  number: secret,
  complement: secret,
  condominium_name: secret,
  private_notes: secret,
  sale_price_cents: 65_000_000,
  accepts_financing: true,
  accepts_exchange: false,
  private_area: "82.5",
  total_area: "95",
  total_area_unit: "square_meter",
  bedrooms: 3,
  suites: 1,
  bathrooms: 2,
  parking_spaces: 2,
  guarantees: [],
  reference_points: [secret],
  missing: [],
  can_manage: true,
  has_price_history: false,
  created_at: "2026-12-01T15:00:00Z",
  updated_at: "2026-12-20T15:00:00Z",
};

type Start = { rows?: Row[]; catalogue_enabled?: true; permissions?: string[] };

async function serve(page: Page, { rows: given = offered, catalogue_enabled, permissions = ["workspace:write", "property:read"] }: Start = {}) {
  let rows = given;
  const sent: { what: string; body: unknown }[] = [];
  await page.route("**/api/me", (route) =>
    route.fulfill({
      json: {
        data: { ...owner, properties_enabled: true, catalogue_enabled, workspace: { ...owner.workspace, permissions } },
      },
    }),
  );
  await page.route("**/api/profile", (route) =>
    route.fulfill({
      json: {
        data: {
          public: {
            ...{ professional_name: "Ana Exemplo", presentation: null, photo_url: null },
            creci: { number: "00000", state: "GO", type: "individual", status: "active" },
            ...{ cities: ["Goiânia"], neighborhoods: [], specialties: [], languages: [] },
          },
          private: { has_creci_card: false, phones: [], social_links: [] },
          ...{ steps: [], missing_publishing_items: [] },
        },
      },
    }),
  );
  await page.route(/\/api\/properties\/[-\da-f]+$/, (route) => route.fulfill({ json: { data: property } }));
  await page.route(/\/api\/catalogue\//, (route) => {
    const request = route.request();
    const { pathname, searchParams } = new URL(request.url());
    const place = pathname.replace("/api/catalogue", "");
    const status = successStatus(request);
    const say = (data: unknown, more = {}) => route.fulfill({ status, json: { data, ...more } });
    const asked = [...rows, free].find(({ property_id }) => place.includes(property_id)) ?? free;
    if (request.method() !== "GET") sent.push({ what: `${request.method()} ${place}`, body: request.postDataJSON() });
    if (place === "/participation") {
      const participation: Schemas["CatalogueParticipationDto"] = {
        ...{ is_open: true, is_blocked: false, missing: [], rules_version: 1, accepted_rules_version: 1 },
        ...{ partner_whatsapp: "+5562999990000", has_offers: true, version: 1 },
      };
      return say(participation);
    }
    if (place === "/notices") return say({ offers_to_confirm: 0, waiting_requests: 0, lines: [] });
    if (place === "/brokers/search") return say(bruno);
    if (place === "/desk/confirm") {
      rows = rows.map((each) => ({ ...each, restored_from: null, holds: [], is_shown: true }));
      return say(rows);
    }
    if (place === "/desk") {
      const data = searchParams.get("is_offered") === "false" ? [free] : rows;
      return say(data, { meta: { page: 1, per_page: Number(searchParams.get("per_page")), total: data.length } });
    }
    if (request.method() === "DELETE") {
      rows = rows.filter((each) => each !== asked);
      return say({ ...asked, audience: null, offer_id: null, is_shown: false });
    }
    if (request.method() === "PUT") {
      const saved = { ...asked, offer_id: id(600), audience: "everyone" as const, is_shown: true, holds: [], version: asked.version + 1 };
      rows = [saved, ...rows.filter((each) => each !== asked)];
      return say(saved);
    }
    if (place.startsWith("/desk/")) return say(draftOf(asked));
    return route.fulfill({ status: 404, json: { error: { code: "not_found", field: null, message: "Não encontrado" } } });
  });
  return sent;
}

async function open(page: Page, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
}

const main = (page: Page) => page.getByRole("main");
const sheetOf = (page: Page) => page.getByRole("dialog");
const step = (page: Page, name: string) => sheetOf(page).getByRole("heading", { level: 3, name });
const next = (page: Page) => sheetOf(page).getByRole("button", { name: "Continuar" }).click();

async function choose(page: Page) {
  await main(page).getByRole("button", { name: "Pôr um imóvel" }).click();
  await sheetOf(page).getByRole("button", { name: /^Escolher/ }).click();
  await expect(step(page, "Textos e fotos")).toBeVisible();
  // Nothing goes on before the data of the property are on the screen.
  await expect(sheetOf(page).getByText("Tipo", { exact: true })).toBeVisible();
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`offers a property step by step, ${width}px ${colorScheme}`, async ({ page }) => {
      const sent = await serve(page, { catalogue_enabled: true });
      await open(page, width, colorScheme);
      await expect(main(page).getByText("Fora: sem autorização de venda").first()).toBeVisible();
      await expectAccessible(page, width);
      await choose(page);
      await expectAccessible(page, width);
      await sheetOf(page).getByRole("checkbox", { name: checked }).click();
      await next(page);
      await expect(step(page, "Onde aparece")).toBeFocused();
      await expect(sheetOf(page).getByRole("checkbox", { name: "No meu site" })).toHaveCount(0);
      await expectAccessible(page, width);
      await next(page);
      await expect(step(page, "Quem vê no catálogo")).toBeFocused();
      await sheetOf(page).getByRole("radio", { name: "Só quem eu escolher" }).click();
      await sheetOf(page).getByLabel("Estado (UF)").selectOption("GO");
      await sheetOf(page).getByLabel("Número do CRECI").fill("11111");
      await sheetOf(page).getByLabel("Número do CRECI").press("Enter");
      await expect(sheetOf(page).getByText("Bruno Inventado entrou na lista.")).toBeAttached();
      await expect(sheetOf(page).getByLabel("Número do CRECI")).toBeFocused();
      await expectAccessible(page, width);
      await next(page);
      await expect(step(page, "Autorização do proprietário")).toBeFocused();
      await expect(sheetOf(page).getByRole("checkbox", { name: partners })).not.toBeChecked();
      await sheetOf(page).getByRole("checkbox", { name: partners }).click();
      await expectAccessible(page, width);
      await next(page);
      await expect(step(page, "Como os outros vão ver")).toBeFocused();
      const preview = sheetOf(page).getByRole("group", { name: "Como os outros vão ver" });
      await expect(preview).toContainText("Setor Inventado");
      await expect(preview).not.toContainText(secret);
      await expectAccessible(page, width);
      expect(sent.filter(({ what }) => what.startsWith("PUT"))).toEqual([]);
      await sheetOf(page).getByRole("button", { name: "Pôr no catálogo" }).click();
      await expect(page.getByText("Imóvel no catálogo.")).toBeVisible();
      await expect(sheetOf(page)).toHaveCount(0);
      expect(sent.at(-1)?.body).toMatchObject({ audience: "chosen", readers: [{ number: "11111", state: "GO" }], confirms_partners: true });
    });
  }
}

for (const leaves of ["at once", "after the list is read again"]) {
  test(`takes one out with the keyboard, and the focus goes to the next, with a question that leaves ${leaves}`, async ({ page }) => {
    await serve(page, { catalogue_enabled: true });
    await open(page, 1280);
    await main(page).getByRole("button", { name: "Mais ações de IM-0001" }).press("Enter");
    await main(page).getByRole("button", { name: "Tirar do catálogo IM-0001" }).press("Enter");
    const question = page.getByRole("alertdialog");
    await expect(question.getByText("Outros corretores deixam de ver agora.", { exact: false })).toBeVisible();
    if (leaves !== "at once") {
      await page.addStyleTag({
        content: "@keyframes slow{to{opacity:0}} [role=alertdialog][data-state=closed]{animation:slow 1.5s !important}",
      });
    }
    await question.getByRole("button", { name: "Tirar do catálogo" }).press("Enter");
    await expect(page.getByText("Imóvel fora do catálogo.")).toBeVisible();
    await expect(main(page).getByRole("list", { name: "Meus no catálogo" }).locator("> li").first()).toBeFocused();
  });
}

test("after a restore, one button confirms the ones to everybody", async ({ page }) => {
  const waiting = { is_shown: false, holds: ["restored" as const], restored_from: "2027-01-09T06:00:00Z" };
  const sent = await serve(page, { catalogue_enabled: true, rows: [row(1, waiting), row(2, waiting)] });
  await open(page, 360);
  await expect(main(page).getByText("09/01/2027, às 03:00", { exact: false })).toBeVisible();
  await expectAccessible(page, 360);
  await main(page).getByRole("button", { name: "Confirmar os 2 imóveis" }).click();
  await expect(page.getByText("2 imóveis confirmados.")).toBeVisible();
  await expect(main(page).getByRole("heading", { name: "Confirme os seus imóveis para voltarem ao catálogo" })).toHaveCount(0);
  await expect(main(page).getByRole("heading", { name: "Meus no catálogo" })).toBeFocused();
  expect(sent.map(({ what }) => what)).toEqual(["POST /desk/confirm"]);
});

test("the assistant reads, and changes nothing", async ({ page }) => {
  await serve(page, { catalogue_enabled: true, permissions: ["property:read"] });
  await open(page, 360);
  await expect(main(page).getByText("Fora: sem autorização de venda").first()).toBeVisible();
  await expect(main(page).getByRole("button", { name: "Pôr um imóvel" })).toHaveCount(0);
  await main(page).getByRole("button", { name: "Mais ações de IM-0001" }).click();
  await expect(main(page).getByRole("link", { name: /^Ver como os outros veem/ })).toBeVisible();
  await expect(main(page).getByRole("button", { name: /^Tirar do catálogo/ })).toHaveCount(0);
});

test("with the catalogue off, the page does not exist and nothing is asked", async ({ page }) => {
  const asked: string[] = [];
  page.on("request", (request) => void (request.url().includes("/api/catalogue") && asked.push(request.url())));
  await serve(page);
  await open(page, 1280);
  await expect(main(page).getByRole("heading", { name: "Página não encontrada" })).toBeVisible();
  expect(asked).toEqual([]);
});

test("nothing is lost with the text at 200% on the narrowest phone", async ({ page }) => {
  await largeText(page);
  await serve(page, { catalogue_enabled: true });
  await page.goto(path);
  await expect(main(page).getByText("Fora: sem autorização de venda").first()).toBeVisible();
  await expectNothingLost(page);
  await choose(page);
  await sheetOf(page).getByRole("checkbox", { name: checked }).click();
  await expectNothingLost(page, sheetOf(page).getByRole("button", { name: "Continuar" }));
  await next(page);
  await expectNothingLost(page);
  await next(page);
  await sheetOf(page).getByRole("radio", { name: "Só quem eu escolher" }).click();
  await expectNothingLost(page);
  await sheetOf(page).getByRole("radio", { name: "Todos os corretores do catálogo" }).click();
  await next(page);
  await sheetOf(page).getByRole("checkbox", { name: partners }).click();
  await expectNothingLost(page);
  await next(page);
  await expectNothingLost(page, sheetOf(page).getByRole("button", { name: "Pôr no catálogo" }));
});
