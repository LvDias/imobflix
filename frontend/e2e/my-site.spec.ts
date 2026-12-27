import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { answerOf } from "./broker-site-api";
import { clickLeavingTheField } from "./click-leaving-the-field";
import { expectNothingLost, largeText } from "./large-text";
import { templates } from "./site-templates-looks";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];
type Site = Schemas["MySiteDto"];
type Listing = Schemas["MySiteListingRowDto"];
type Draft = Schemas["MySiteListingDto"];

// It has to open: a photo that does not is not offered.
const picture = "/icon1.png";
const id = (index: number) => `0193e0a0-0000-7000-8000-e${String(index).padStart(11, "0")}`;
const late = "Quem já abriu o site pode ver a foto por até 1 hora.";

const newSite: Site = {
  version: 0,
  state: "off",
  off_reason: null,
  missing: [],
  address: null,
  suggested_address: "ana-exemplo",
  address_changes_left: 5,
  accent: "black",
  headline: null,
  whatsapp: null,
  portrait: null,
  has_active_form: false,
  listings: { chosen: 0, shown: 0, shown_for_sale: 0, shown_for_rent: 0, with_hold: 0, waiting_check: 0 },
  is_indexed: false,
  look: { from: { ready: "showcase", template_id: null }, home: [], opening: { picture: null, size: "large" }, contact_page: { picture: null } },
  look_name: "Vitrine",
  own_template_state: null,
  look_notices: [],
  is_look_unreadable: false,
  has_previous_look: false,
};

const sale = { purpose: "sale", price_cents: 65_000_000, authorization_ends_on: "2099-12-31", holds: [] } satisfies Listing["purposes"][number];
const row = (index: number, more: Partial<Listing> = {}): Listing => ({
  property_id: id(index),
  code: `IM-${String(index).padStart(4, "0")}`,
  title: "Apartamento de 3 quartos com varanda e vista para o parque, Setor Inventado",
  cover: [{ url: picture, width: 320, height: 240 }],
  is_chosen: true,
  is_shown: true,
  is_reserved: false,
  highlight_position: null,
  holds: [],
  purposes: [sale],
  has_changed_text: false,
  new_photos: 0,
  version: 3,
  ...more,
});

const chosen = [
  row(1, { is_shown: false, holds: ["not_checked"], title: "Casa em condomínio, Residencial Inventado das Palmeiras Altas" }),
  row(2, { highlight_position: 1, new_photos: 2 }),
  row(3, { highlight_position: 2, is_reserved: true, has_changed_text: true }),
  row(4, {
    title: "Sala comercial, Centro",
    purposes: [sale, { purpose: "rent", price_cents: 250_000, authorization_ends_on: "2026-12-20", holds: ["authorization_over"] }],
  }),
  row(5, {
    title: "Lote, Jardim Inventado",
    is_shown: false,
    holds: ["no_photo"],
    purposes: [{ ...sale, price_cents: null, holds: ["no_authorization", "no_price"] }],
  }),
];

const readySite: Site = {
  ...newSite,
  version: 4,
  address: "ana-exemplo",
  suggested_address: null,
  headline: "Ajudo famílias a encontrar a casa certa.",
  whatsapp: "5562999990000",
  has_active_form: true,
  listings: { chosen: 5, shown: 3, shown_for_sale: 3, shown_for_rent: 0, with_hold: 3, waiting_check: 1 },
};

type Start = { site?: Partial<Site>; permissions?: string[]; site_enabled?: true; presentation?: string };

async function serve(page: Page, { site: more, permissions, site_enabled = true, presentation = "Trabalho com imóveis desde 2015." }: Start = {}) {
  let site: Site = { ...readySite, ...more };
  let form: Schemas["SiteFormSettingsDto"] = {
    version: site.version,
    is_active: site.has_active_form,
    consent_text: site.has_active_form ? "Autorizo Ana Exemplo a falar comigo. Contato: ana@exemplo.com." : null,
  };
  let listings = site.listings.chosen > 0 ? [...chosen, ...others] : others;
  const texts = new Map<string, Partial<Draft>>();
  const elsewhere = (of: string, more: Partial<Listing>) => {
    listings = listings.map((each) => (each.property_id === of ? { ...each, ...more, version: each.version + 1 } : each));
  };
  const asked: string[] = [];
  await page.route("**/api/me", (route) =>
    route.fulfill({
      json: {
        data: {
          ...owner,
          ...{ properties_enabled: true, site_enabled },
          workspace: { ...owner.workspace, permissions: permissions ?? [...(owner.workspace?.permissions ?? []), "property:read", "property:write"] },
        },
      },
    }),
  );
  await page.route("**/api/properties/*-notices?*", (route) =>
    route.fulfill({ json: { data: [], meta: { page: 1, per_page: 5, total: 0 } } }),
  );
  await page.route(/\/api\/properties(\?|\/side-requests)/, (route) =>
    route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 } } }),
  );
  await page.route("**/api/profile", (route) =>
    route.fulfill({
      json: {
        data: {
          public: {
            ...{ professional_name: "Ana Exemplo", presentation, photo_url: picture },
            creci: { number: "00000", state: "GO", type: "individual", status: "active" },
            ...{ cities: ["Goiânia"], neighborhoods: [], specialties: [], languages: [] },
          },
          private: { has_creci_card: false, phones: [], social_links: [] },
          ...{ steps: [], missing_publishing_items: [] },
        },
      },
    }),
  );
  await page.route(/\/api\/site(\/|\?|$)/, (route) => {
    const request = route.request();
    const { pathname, searchParams } = new URL(request.url());
    const path = pathname.replace("/api/site", "");
    asked.push(`${request.method()} ${path}`);
    const say = (data: Site | typeof form | Listing | Draft | Schemas["SiteAddressAvailabilityDto"]) => route.fulfill({ json: { data } });
    const refuse = (status: number, code: string, message: string, field: string | null = null) =>
      route.fulfill({ status, json: { error: { code, field, message } } });
    const stale = () => refuse(409, "conflict", "Mudou em outro lugar.");
    const rowOf = () => listings.find(({ property_id }) => path.endsWith(property_id))!;
    if (request.method() === "DELETE") {
      const { property_id, version } = rowOf();
      if (Number(searchParams.get("version")) !== version) return stale();
      elsewhere(property_id, { is_chosen: false, is_shown: false, highlight_position: null, holds: ["not_checked"] });
      return say(rowOf());
    }
    if (request.method() === "PUT") {
      const body = request.postDataJSON();
      if (path === "/form") {
        if (body.version !== form.version) return stale();
        const { consent_text, is_active, policy_url } = body;
        form = { consent_text, is_active, policy_url, notice: null, consent_version: 1, version: form.version + 1 };
        site = { ...site, has_active_form: body.is_active };
        return say(form);
      }
      if (path === "/highlights") {
        listings = listings.map((each) => {
          const place = body.property_ids.indexOf(each.property_id);
          return { ...each, highlight_position: place < 0 ? null : place + 1 };
        });
        return route.fulfill({ status: 204 });
      }
      if (path.startsWith("/listings/")) {
        const change: Schemas["SaveMySiteListingBody"] = body;
        const { holds, new_photos, property_id, purposes, version } = rowOf();
        if (change.version !== version || change.source_hash !== draftOf(rowOf()).source_hash) return stale();
        const phone = [change.title, change.description].join(" ").match(/\(\d{2}\) \d{5}-\d{4}/)?.[0];
        if (phone && !change.accepts_findings) {
          return refuse(422, "validation_error", `Os textos parecem ter: telefone “${phone}”. Confira antes de salvar.`, "accepts_findings");
        }
        const left = holds.filter((hold) => hold !== "not_checked");
        texts.set(property_id, { site_title: change.title, site_description: change.description });
        elsewhere(property_id, {
          is_chosen: true,
          is_shown: left.length === 0 && purposes.some((purpose) => purpose.holds.length === 0),
          holds: left,
          has_changed_text: false,
          new_photos: change.keeps_new_photos ? new_photos : 0,
        });
        return say(rowOf());
      }
      if (body.version !== site.version) return stale();
      const change: Partial<Site> = {
        "": { accent: body.accent, headline: body.headline, whatsapp: body.whatsapp?.replace("+", "") ?? null },
        "/address": { address: body.address, suggested_address: null },
        "/portrait": { portrait: body.is_used ? { images: [{ url: picture, width: 160, height: 160 }], is_outdated: false } : null },
        "/state": { state: body.is_on ? ("on" as const) : ("off" as const) },
      }[path]!;
      site = { ...site, ...change, version: site.version + 1 };
      return say(site);
    }
    if (path === "/form") return say(form);
    if (path === "/templates") return route.fulfill({ json: { data: { ready: templates, own: [], unreadable: [] } } });
    if (path === "/address-availability") return say({ is_available: true });
    if (path.startsWith("/listings/")) return say({ ...draftOf(rowOf()), ...texts.get(rowOf().property_id) });
    if (path === "/listings") {
      let data = listings.filter(({ is_chosen }) => is_chosen === (searchParams.get("is_chosen") !== "false"));
      if (searchParams.get("only_ready") === "true") data = data.filter(({ purposes }) => purposes[0].holds.length === 0);
      if (searchParams.get("has_hold") === "true") data = data.filter(({ holds, purposes }) => holds.length > 0 || purposes.some((each) => each.holds.length > 0));
      return route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length } } });
    }
    return say(site);
  });
  await page.route(/\/api\/properties\/0193e0a0-0000-7000-8000-e\d+$/, (route) => route.fulfill({ json: { data: property } }));
  return { asked, elsewhere };
}

const others = [
  row(8, { is_chosen: false, is_shown: false, holds: ["not_checked"] }),
  row(9, { is_chosen: false, is_shown: false, holds: ["not_checked"], title: "Galpão, Distrito Inventado", purposes: [{ ...sale, holds: ["no_authorization"] }] }),
];

const draftOf = (listing: Listing): Draft => ({
  ...listing,
  source_hash: "lido",
  automatic_title: listing.title,
  site_title: null,
  site_description: "Apartamento claro, com sol da manhã.",
  property_description: "Apartamento claro, com sol da manhã e cozinha nova.",
  photos: [1, 2, 3].map((place) => ({
    photo_id: id(100 + place),
    is_chosen: place < 3,
    caption: place === 1 ? "Sala com varanda" : null,
    images: [{ url: picture, width: 640, height: 480 }],
  })),
});

const property: Schemas["PropertyDto"] = {
  id: id(1),
  code: "IM-0001",
  version: 7,
  title: "Casa em condomínio",
  automatic_title: "Casa em condomínio",
  title_is_manual: false,
  status: "available",
  purpose: "sale",
  category: "condominium_house",
  state: "GO",
  city: "Goiânia",
  district: "Setor Inventado",
  sale_price_cents: 65_000_000,
  accepts_financing: true,
  accepts_exchange: false,
  private_area: "182.5",
  total_area: "300",
  total_area_unit: "square_meter",
  bedrooms: 3,
  suites: 1,
  bathrooms: 2,
  parking_spaces: 2,
  guarantees: [],
  reference_points: [],
  missing: [],
  can_manage: true,
  has_price_history: false,
  created_at: "2026-12-01T15:00:00Z",
  updated_at: "2026-12-20T15:00:00Z",
};

const main = (page: Page) => page.getByRole("main");
const button = (page: Page, name: string | RegExp) => main(page).getByRole("button", { name });
const heading = (page: Page, name: string) => main(page).getByRole("heading", { level: 2, name });
const next = (page: Page) => button(page, "Continuar").click();

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test.describe(`${width}px ${colorScheme}`, () => {
      test("the four steps, up to the site on the air", async ({ page }) => {
        await serve(page, { site: { ...newSite } });
        await open(page, "/meu-site", width, colorScheme);
        await expect(heading(page, "Endereço")).toBeVisible();
        await expectAccessible(page, width);
        await next(page);
        await expect(heading(page, "Aparência")).toBeFocused();
        await expectAccessible(page, width);
        await main(page).getByText("Azul", { exact: true }).click();
        await main(page).getByRole("radio", { name: /^Usar no site/ }).press("Space");
        await next(page);
        await expect(heading(page, "Contato")).toBeFocused();
        await expectAccessible(page, width);
        await next(page);
        await expect(main(page).getByText("Troque [seu contato] por um telefone ou e-mail.")).toBeVisible();
        await expect(main(page).getByLabel("Texto da autorização")).toBeFocused();
        await main(page).getByLabel("Texto da autorização").fill("Autorizo Ana Exemplo a falar comigo. Contato: ana@exemplo.com.");
        await next(page);
        await expect(heading(page, "Imóveis")).toBeFocused();
        await expectAccessible(page, width);
        await button(page, "Pular por enquanto").press("Enter");
        await expect(main(page).getByText("Seu site está pronto para conferir.")).toBeVisible();
        await expectAccessible(page, width);
        await button(page, "Ligar site").press("Enter");
        const question = page.getByRole("alertdialog", { name: "Ligar o seu site?" });
        await expect(question).toBeVisible();
        await expectAccessible(page, width);
        await question.getByRole("button", { name: "Ligar" }).press("Enter");
        await expect(main(page).getByText("No ar", { exact: true })).toBeVisible();
        await expect(main(page).getByRole("link", { name: /\/corretor\/ana-exemplo/ })).toBeFocused();
        await expectAccessible(page, width);
      });

      test("the page, with each row and its sheet", async ({ page }) => {
        await serve(page, { site: { state: "on" } });
        await open(page, "/meu-site", width, colorScheme);
        await expect(main(page).getByText("No ar", { exact: true })).toBeVisible();
        await expectAccessible(page, width);
        for (const [name, action, title] of [
          ["Endereço", "Alterar Endereço", "Alterar endereço"],
          ["Aparência", "Editar Aparência", "Editar aparência"],
          ["Contato", "Editar Contato", "Editar contato"],
        ]) {
          await button(page, new RegExp(`^${name}`)).press("Enter");
          await button(page, action).press("Enter");
          await expect(page.getByRole("dialog", { name: title })).toBeVisible();
          await expectAccessible(page, width);
          await page.keyboard.press("Escape");
          await expect(button(page, action)).toBeFocused();
        }
      });

      test("the properties, their reasons, and the check of the texts", async ({ page }) => {
        await serve(page, { site: { state: "on" } });
        await open(page, "/meu-site#imoveis-no-site", width, colorScheme);
        await expect(main(page).getByText("Lote, Jardim Inventado")).toBeVisible();
        await button(page, "Mais ações de IM-0002").press("Enter");
        await button(page, /^e mais 2/).press("Enter");
        await expectAccessible(page, width);
        await button(page, /^Ver a diferença/).press("Enter");
        const checking = page.getByRole("dialog", { name: "Conferir textos e fotos" });
        await expect(checking.getByText("Apartamento claro, com sol da manhã e cozinha nova.")).toBeVisible();
        await expect(checking.getByText(late, { exact: false })).toBeVisible();
        await expect(checking.getByText("182,5 m²")).toBeVisible();
        await expectAccessible(page, width);
        await page.keyboard.press("Escape");
        await button(page, "Escolher imóveis").press("Enter");
        const choosing = page.getByRole("dialog", { name: "Escolher imóveis" });
        await choosing.getByRole("checkbox", { name: "Só os que podem ir ao site" }).press("Space");
        await expect(choosing.getByText("Falta a autorização para anunciar.")).toBeVisible();
        await expectAccessible(page, width);
      });
    });
  }
}

test("leaving the address with a mistake moves nothing under the mouse", async ({ page }) => {
  await serve(page);
  await open(page, "/meu-site#endereco", 360);
  await button(page, "Alterar Endereço").click();
  const sheet = page.getByRole("dialog", { name: "Alterar endereço" });
  await sheet.getByRole("textbox").fill("ana-");
  await clickLeavingTheField(page, sheet.getByRole("button", { name: "Salvar" }));
  await expect(sheet.getByText(/sem começar nem terminar com hífen/)).toBeVisible();
});

test("a property taken off gives the focus to the next one", async ({ page }) => {
  await serve(page);
  await open(page, "/meu-site#imoveis-no-site", 360);
  await button(page, "Mais ações de IM-0002").press("Enter");
  await button(page, "Tirar do site IM-0002").press("Enter");
  await expect(page.getByText("Imóvel fora do site.")).toBeVisible();
  await expect(page.getByText(late)).toBeVisible();
  await expect(main(page).getByRole("listitem").filter({ hasText: "O texto do imóvel mudou" })).toBeFocused();
});

test("“Desfazer” brings the property back to its place, still telling of the new photos", async ({ page }) => {
  const { asked } = await serve(page);
  await open(page, "/meu-site#imoveis-no-site", 360);
  await button(page, "Mais ações de IM-0002").press("Enter");
  await button(page, "Tirar do site IM-0002").press("Enter");
  await expect(page.getByText("Imóvel fora do site.")).toBeVisible();
  await expect(button(page, "Mais ações de IM-0002")).toHaveCount(0);
  await page.getByRole("button", { name: "Desfazer" }).press("Enter");
  await expect(page.getByText("Imóvel de volta ao site.")).toBeVisible();
  await expect(main(page).getByRole("listitem").filter({ hasText: "2 fotos novas" })).toBeVisible();
  await expect(button(page, "Antes: IM-0002")).toHaveAttribute("aria-disabled", "true");
  await expect(button(page, "Depois: IM-0002")).toBeVisible();
  const writes = asked.filter((each) => !each.startsWith("GET"));
  expect(writes).toEqual([`DELETE /listings/${id(2)}`, `PUT /listings/${id(2)}`, "PUT /highlights"]);
});

test("a check is refused over another device, and for what looks like a phone, before it goes to the list", async ({ page }) => {
  const { elsewhere } = await serve(page);
  await open(page, "/meu-site#imoveis-no-site", 360);
  await expect(main(page).getByText("Falta conferir", { exact: true })).toBeVisible();
  await button(page, "Mais ações de IM-0001").press("Enter");
  await button(page, "Conferir textos e fotos IM-0001").press("Enter");
  const sheet = page.getByRole("dialog", { name: "Conferir textos e fotos" });
  const mark = sheet.getByRole("checkbox", { name: /^Conferi os textos e as fotos/ });
  const save = sheet.getByRole("button", { name: "Salvar" });
  await expect(sheet.getByText("182,5 m²")).toBeVisible();
  await mark.press("Space");
  elsewhere(id(1), {});
  await save.press("Enter");
  await expect(sheet.getByText(/Estes dados foram alterados em outro lugar/)).toBeVisible();
  await sheet.getByRole("button", { name: "Recarregar" }).press("Enter");
  await expect(mark).not.toBeChecked();
  await expect(sheet.getByText("182,5 m²")).toBeVisible();

  await sheet.getByLabel("Descrição no site").fill("Ligue (62) 99999-0000.");
  await mark.press("Space");
  await save.press("Enter");
  await expect(sheet.getByText("Os textos parecem ter: telefone “(62) 99999-0000”. Confira antes de salvar.")).toBeVisible();
  await expectAccessible(page, 360);
  await mark.press("Space");
  await save.press("Enter");
  await expect(page.getByText("Textos e fotos salvos.")).toBeVisible();
  await expect(sheet).toHaveCount(0);
  await expect(main(page).getByText("Falta conferir", { exact: true })).toHaveCount(0);
});

test("the highlights change place with the keyboard, and the focus stays in the row", async ({ page }) => {
  await serve(page);
  await open(page, "/meu-site#imoveis-no-site", 360);
  await button(page, "Depois: IM-0002").press("Enter");
  await expect(main(page).getByText("Destaque movido para a posição 2 de 2.")).toBeAttached();
  await expect(button(page, "Antes: IM-0002")).toBeFocused();
});

test("the narrowest phone with the text at 200% loses nothing", async ({ page }) => {
  await largeText(page);
  await serve(page, { site: { state: "on" } });
  await page.goto("/meu-site#imoveis-no-site");
  await expect(main(page).getByText("Lote, Jardim Inventado")).toBeVisible();
  await button(page, "Mais ações de IM-0002").press("Enter");
  await expectNothingLost(page);
  await button(page, /^Ver a diferença/).press("Enter");
  const checking = page.getByRole("dialog", { name: "Conferir textos e fotos" });
  await expect(checking.getByRole("checkbox", { name: "Mostrar a foto 1" })).toBeVisible();
  await expectNothingLost(page, checking.getByRole("button", { name: "Salvar" }));
});

test("the steps with the text at 200% lose nothing", async ({ page }) => {
  await largeText(page);
  await serve(page, { site: { ...newSite } });
  await page.goto("/meu-site");
  for (const name of ["Endereço", "Aparência"]) {
    await expect(heading(page, name)).toBeVisible();
    await expectNothingLost(page, button(page, "Continuar"));
    await next(page);
  }
  await expect(heading(page, "Contato")).toBeVisible();
  await expectNothingLost(page, button(page, "Continuar"));
});

test("“Voltar para Meu site” of the preview opens this page, with the focus on its title", async ({ page }) => {
  const documents: string[] = [];
  await serve(page);
  await page.route(/\/api\/site\/preview(\/listings.*|\?.*)?$/, (route) => {
    const url = new URL(route.request().url());
    url.pathname = url.pathname.replace("/api/site/preview", "/api/public/sites/modelo-showcase");
    const { status, body } = answerOf(url);
    return route.fulfill({ status, json: body });
  });
  await page.route(/\/api\/public\/site-(photos|portraits)\//, (route) =>
    route.fulfill({ contentType: "image/svg+xml", body: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 3" />' }),
  );
  await open(page, "/meu-site/previa", 360);
  const bar = page.getByRole("group", { name: "Prévia. Só você vê esta página." });
  await expect(page.getByRole("heading", { level: 1, name: "Ana Exemplo" })).toBeVisible();
  page.on("request", (request) => {
    if (request.resourceType() === "document") documents.push(request.url());
  });
  await bar.getByRole("button", { name: "Voltar para Meu site" }).press("Enter");
  await expect(page).toHaveURL(/\/meu-site$/);
  await expect(bar).toHaveCount(0);
  await expect(page.getByRole("heading", { level: 1, name: "Meu site" })).toBeFocused();
  await expect(main(page).getByRole("region", { name: "Modelo" })).toBeVisible();
  await expect(page.getByText("Ninguém vê o seu site.")).toBeVisible();
  expect(documents).toEqual([]);
});

test("Início tells what left the site, and the menu leads to it", async ({ page }) => {
  await serve(page, { site: { state: "on" } });
  await open(page, "/", 1280);
  const block = main(page).getByRole("region", { name: /^Imóveis que saíram do site/ });
  await expect(block.getByRole("listitem")).toHaveCount(3);
  await expectAccessible(page, 1280);
  await page.getByRole("link", { name: "Meu site", exact: true }).press("Enter");
  await expect(main(page).getByRole("heading", { level: 1, name: "Meu site" })).toBeVisible();
});

for (const [who, more] of [
  ["a member who only reads", { permissions: ["customer:read", "property:read"] }],
  ["an account without the site", { site_enabled: undefined }],
] as const) {
  test(`for ${who} it is a page that does not exist, and nothing is asked`, async ({ page }) => {
    const { asked } = await serve(page, { ...more, permissions: "permissions" in more ? [...more.permissions] : undefined });
    if (who.startsWith("an account")) {
      await page.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, properties_enabled: true } } }));
    }
    await open(page, "/meu-site", 1280);
    await expect(page.getByRole("heading", { level: 1, name: "Página não encontrada" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Meu site" })).toHaveCount(0);
    expect(asked).toEqual([]);
  });
}
