import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expectNothingLost, largeText } from "./large-text";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];
type Received = Schemas["ReceivedAddressRequestDto"];
type Sent = Schemas["SentAddressRequestDto"];

const id = (index: number) => `0193e0a0-0000-7000-8000-c${String(index).padStart(11, "0")}`;
const path = "/imoveis/catalogo/pedidos";
const street = "Rua Inventada das Palmeiras";

const received = (index: number, more: Partial<Received> = {}): Received => ({
  id: id(index),
  code: `IM-${String(index).padStart(4, "0")}`,
  property_id: id(100 + index),
  property_title: "Apartamento de 3 quartos com varanda e vista para o parque, Setor Inventado",
  asker_name: "Bruno Inventado das Laranjeiras",
  asker_creci: "GO 11111",
  asker_whatsapp: "+5562999990000",
  is_asker_erased: false,
  reason: "evaluation",
  status: "open",
  asked_at: "2026-12-27T17:05:00Z",
  expires_at: "2099-01-03T17:05:00Z",
  opened_on: [],
  version: 1,
  ...more,
});

const receivedOnes = [
  received(1),
  received(2, { asker_name: "Caio Inventado" }),
  received(3, { status: "released", released_until: "2099-01-26", opened_on: ["2026-12-27", "2026-12-28"], answered_by: "Ana Exemplo" }),
  received(4, { status: "ended", end_cause: "participation", ended_at: "2027-01-10T12:00:00Z", asker_whatsapp: null }),
];

const captor = { professional_name: "Ana Exemplo das Palmeiras", creci: { number: "00000", state: "GO", is_company: true } };
const sentOnes: Sent[] = [
  { id: id(11), code: "IM-0077", offer_id: id(201), captor, reason: "visit", status: "open", asked_at: "2026-12-27T17:05:00Z", expires_at: "2099-01-03T17:05:00Z", opened_on: [], version: 1 },
  { id: id(12), code: "IM-0078", offer_id: id(202), captor, captor_whatsapp: "+5562999991111", reason: "customer", status: "released", asked_at: "2026-12-26T17:05:00Z", expires_at: "2099-01-02T17:05:00Z", released_until: "2099-01-26", opened_on: [], version: 2 },
  { id: id(13), code: "IM-0079", offer_id: null, captor: null, reason: "customer", status: "cancelled", end_cause: "restore", asked_at: "2026-12-25T17:05:00Z", expires_at: "2027-01-01T17:05:00Z", ended_at: "2026-12-26T17:05:00Z", opened_on: [], version: 2 },
];

const property: Schemas["PropertyDto"] = {
  id: id(101), code: "IM-0001", version: 1, title: "Apartamento", automatic_title: "Apartamento", title_is_manual: false,
  status: "available", purpose: "sale", category: "apartment", state: "GO", city: "Goiânia", district: "Setor Inventado",
  street, number: "1000", complement: "Fundos", block: "B", unit: "302", floor: 3, condominium_name: "Residencial Exemplo", zip_code: "74000000",
  total_area_unit: "square_meter", guarantees: [], reference_points: [], missing: [], can_manage: true, has_price_history: false,
  created_at: "2026-12-01T15:00:00Z", updated_at: "2026-12-20T15:00:00Z",
};

async function serve(page: Page, { catalogue_enabled = true } = {}) {
  let rows = receivedOnes;
  const asked: string[] = [];
  await page.route("**/api/me", (route) =>
    route.fulfill({
      json: {
        data: {
          ...owner,
          properties_enabled: true,
          ...(catalogue_enabled && { catalogue_enabled }),
          workspace: { ...owner.workspace, permissions: [...(owner.workspace?.permissions ?? []), "property:read", "property:write"] },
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
  await page.route(/\/api\/properties\/0193e0a0-0000-7000-8000-c\d+$/, (route) => route.fulfill({ json: { data: property } }));
  await page.route("**/api/catalogue/**", (route) => {
    const request = route.request();
    const { pathname, searchParams } = new URL(request.url());
    asked.push(`${request.method()} ${pathname}`);
    const waiting = rows.filter(({ status }) => status === "open");
    if (pathname.endsWith("/participation")) {
      return route.fulfill({
        json: {
          data: {
            ...{ is_open: true, is_blocked: false, missing: [], rules_version: 1, accepted_rules_version: 1 },
            ...{ has_offers: true, partner_whatsapp: "+5562999991111", version: 1 },
          },
        },
      });
    }
    if (pathname.endsWith("/notices")) {
      const lines = waiting.map((one) => ({ kind: "asked", request_id: one.id, code: one.code, professional_name: one.asker_name }));
      return route.fulfill({ json: { data: { offers_to_confirm: 2, waiting_requests: waiting.length, lines } } });
    }
    if (request.method() === "POST") {
      const change: Partial<Received> = pathname.endsWith("/release")
        ? { status: "released", released_until: "2099-01-26" }
        : { status: "refused", answered_at: "2026-12-28T12:00:00Z" };
      rows = rows.map((one) => (pathname.includes(one.id) ? { ...one, ...change, version: one.version + 1 } : one));
      return route.fulfill({ json: { data: rows.find((one) => pathname.includes(one.id)) } });
    }
    const all: (Received | Sent)[] = pathname.endsWith("/sent") ? sentOnes : rows;
    const situation = searchParams.get("situation");
    const data = all.filter(({ status }) =>
      situation === "closed" ? !["open", "released"].includes(status) : !situation || status === situation,
    );
    const meta = { page: 1, per_page: 20, total: data.length };
    return route.fulfill({ json: pathname.endsWith("/sent") ? { data, meta } : { data, meta, waiting: waiting.length } });
  });
  return asked;
}

const main = (page: Page) => page.getByRole("main");
const release = (page: Page) => page.getByRole("dialog", { name: "Liberar endereço" });

async function open(page: Page, address: string, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(address);
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`${width}px ${colorScheme}: both sides, and an address released with the keyboard`, async ({ page }) => {
      await serve(page);
      await open(page, path, width, colorScheme);
      const first = main(page).getByRole("button", { name: /^Liberar endereço do IM-0001/ });
      await expect(first).toBeVisible();
      await expectAccessible(page, width);

      await first.press("Enter");
      const sheet = release(page);
      await expect(sheet.getByText(`${street}, 1000`)).toBeVisible();
      await expectAccessible(page, width);
      const pressOn = async (name: string) => {
        // A key press does not wait for it, as a click does: it is disabled for a moment in each new step.
        await expect(sheet.getByRole("button", { name })).toBeEnabled();
        await sheet.getByRole("button", { name }).press("Enter");
      };
      await pressOn("Continuar");
      await expect(sheet.getByRole("heading", { name: "Por quanto tempo?" })).toBeFocused();
      await pressOn("Continuar");
      await expect(sheet.getByText("Escolha por quanto tempo.")).toBeVisible();
      await expectAccessible(page, width);
      await sheet.getByRole("radio", { name: "15 dias" }).press("Space");
      await pressOn("Continuar");
      const mark = sheet.getByRole("checkbox", { name: "O proprietário concordou em mostrar o endereço a este corretor." });
      await expect(mark).not.toBeChecked();
      await mark.press("Space");
      await expectAccessible(page, width);
      await pressOn("Liberar");
      await expect(sheet).toBeHidden();
      await expect(main(page).getByRole("listitem", { name: /^IM-0002/ })).toBeFocused();
      await expect(page.getByText(street)).toHaveCount(0);
      expect(page.url() + (await page.title())).not.toContain("Inventada");

      await open(page, `${path}?ver=enviados&situacao=todos`, width, colorScheme);
      await expect(main(page).getByRole("link", { name: "Ver endereço do IM-0078" })).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

test("a line of Início leads to the card of its request", async ({ page }) => {
  await serve(page);
  await open(page, "/", 360);
  const line = main(page).getByRole("link", { name: "Caio Inventado pediu o endereço do imóvel IM-0002." });
  await expect(line).toBeVisible();
  await expect(main(page).getByRole("link", { name: "2 imóveis seus esperam a sua confirmação para voltar ao catálogo." })).toBeVisible();
  await expectAccessible(page, 360);
  await line.click();
  await expect(main(page).getByRole("listitem", { name: /^IM-0002/ })).toBeFocused();
});

test("with the text at 200%, nothing is lost in the list, in the question nor in the steps", async ({ page }) => {
  await largeText(page);
  await serve(page);
  await page.goto(`${path}?situacao=todos`);
  await expect(main(page).getByRole("listitem", { name: /^IM-0004/ })).toBeVisible();
  await expectNothingLost(page);
  await main(page).getByRole("button", { name: /^Não liberar o endereço do IM-0001/ }).press("Enter");
  const question = page.getByRole("alertdialog", { name: "Não liberar o endereço?" });
  await expectNothingLost(page, question.getByRole("button", { name: "Não liberar" }));
  await page.keyboard.press("Escape");
  await main(page).getByRole("button", { name: /^Liberar endereço do IM-0001/ }).press("Enter");
  const next = release(page).getByRole("button", { name: "Continuar" });
  await expect(release(page).getByText(`${street}, 1000`)).toBeVisible();
  await expectNothingLost(page, next);
  await next.press("Enter");
  await release(page).getByRole("radio", { name: "7 dias" }).press("Space");
  await expectNothingLost(page, next);
  // Disabled for a moment in each new step.
  await expect(next).toBeEnabled();
  await next.press("Enter");
  await expectNothingLost(page, release(page).getByRole("button", { name: "Liberar" }));
  await page.goto(`${path}?ver=enviados&situacao=todos`);
  await expect(main(page).getByRole("listitem", { name: /^IM-0079/ })).toBeVisible();
  await expectNothingLost(page);
});

test("with the catalogue off, the page does not exist and nothing is asked", async ({ page }) => {
  const asked = await serve(page, { catalogue_enabled: false });
  await open(page, path, 360);
  await expect(page.getByRole("heading", { name: "Página não encontrada" })).toBeVisible();
  await open(page, "/", 360);
  await expect(page.getByRole("heading", { name: "Início" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Catálogo" })).toHaveCount(0);
  expect(asked).toEqual([]);
});
