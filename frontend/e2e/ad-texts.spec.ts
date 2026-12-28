import type { Page } from "@playwright/test";
import { savedProfile } from "../features/profile/components/test-support";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { allowClipboard } from "./clipboard";
import { expectNothingLost, largeText } from "./large-text";
import { expect, owner, test } from "./test";

type Texts = components["schemas"]["PropertyAdTextsDto"];

const flat: components["schemas"]["PropertyDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000f1",
  version: 1,
  code: "IM-0042",
  status: "available",
  title: "Apartamento de 3 quartos, Setor Bueno",
  automatic_title: "Apartamento de 3 quartos, Setor Bueno",
  title_is_manual: false,
  purpose: "sale",
  category: "apartment",
  sale_price_cents: 65_000_000,
  guarantees: [],
  total_area_unit: "square_meter",
  bedrooms: 3,
  district: "Setor Bueno",
  city: "Goiânia",
  state: "GO",
  reference_points: [],
  missing: [],
  can_manage: false,
  has_price_history: false,
  created_at: "2026-12-01T15:00:00Z",
  updated_at: "2026-12-20T15:00:00Z",
};

const permissions = [...(owner.workspace?.permissions ?? []), "property:read", "property:write"];
const warnings = [
  "Cita um valor que não está na ficha do imóvel: “R$ 700.000,00”. Confira se o preço mudou.",
  "Falta o número do seu CRECI. Ele é obrigatório em todo anúncio.",
];

async function serve(page: Page) {
  let texts: Texts = {
    source_hash: "0".repeat(64),
    texts: [{ channel: "portal", text: "Por R$ 700.000,00.\nSol da manhã.", version: 1, has_changed_property: true, warnings }],
  };
  await page.route("**/api/me", (route) =>
    route.fulfill({
      json: {
        data: {
          ...{ ...owner, properties_enabled: true, can_register_properties: true, ad_texts_enabled: true },
          workspace: { ...owner.workspace, permissions },
        },
      },
    }),
  );
  await page.route("**/api/profile", (route) => route.fulfill({ json: { data: savedProfile } }));
  const list = { data: [], meta: { page: 1, per_page: 20, total: 0 } };
  const answers: Record<string, unknown> = {
    "": { data: flat },
    "/photos": { data: [], meta: { version: 3, photos_waiting: null } },
    "/arrival": { data: null },
    "/history": list,
    "/owners": { data: { property_version: 1, owners: [] } },
    "/registry-number": { data: { property_version: 1, masked: null } },
    "/documents": { data: [] },
    "/authorizations": { data: [] },
    "/authorizations/situation": { data: [{ purpose: "sale", standing: null }] },
    "/rentals": { ...list, can_register: true },
    "/rentals/situation": { data: { is_rented: false } },
    "/price-changes": list,
  };
  await page.route(new RegExp(`/api/properties/${flat.id}(/|$)`), (route) => {
    const path = new URL(route.request().url()).pathname.split(flat.id)[1] ?? "";
    if (path === "/ad-texts") return route.fulfill({ json: { data: texts } });
    if (path !== "/ad-texts/portal") return route.fulfill({ json: answers[path] });
    const { text, version } = route.request().postDataJSON() as { text: string; version: number };
    const saved = { channel: "portal" as const, text, version: version + 1, has_changed_property: false, warnings: [] };
    texts = { ...texts, texts: [saved] };
    return route.fulfill({ json: { data: texts } });
  });
}

async function openTexts(page: Page) {
  await page.goto(`/imoveis/${flat.id}#textos-do-anuncio`);
  await expect(page.getByText("O imóvel mudou depois deste texto. Confira antes de copiar.")).toBeVisible();
}
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const form = (page: Page) => page.getByRole("dialog", { name: "Texto do anúncio: Portal" });

// Also run in WebKit, which refuses a copy made after the click.
test("the text is written again from the property, saved and copied", async ({ page, context }) => {
  await allowClipboard(context);
  await serve(page);
  await openTexts(page);
  await button(page, "Editar texto: Portal").click();
  await button(page, "Começar de novo com os dados do imóvel").click();
  await form(page).getByRole("button", { name: "Salvar" }).click();
  await expect(form(page)).toBeHidden();
  await expect(button(page, "Editar texto: Portal")).toBeFocused();
  await button(page, "Copiar texto do portal").click();
  await expect(button(page, "Copiado")).toBeVisible();
  const copied = await page.evaluate(() => navigator.clipboard.readText());
  expect(copied).toContain("Venda: R$ 650.000,00.");
  expect(copied).toContain("CRECI-SP E-123.");
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`the texts and their form have no axe violations at 320px, ${colorScheme}`, async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 800 });
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await serve(page);
    await openTexts(page);
    await expectAccessible(page, 320);
    await button(page, "Editar texto: Portal").click();
    await expect(form(page)).toBeVisible();
    await expectAccessible(page, 320);
  });
}

test("nothing is lost with the text at 200%", async ({ page }) => {
  await largeText(page);
  await serve(page);
  await openTexts(page);
  await expectNothingLost(page);
  await button(page, "Editar texto: Portal").click();
  await expect(form(page)).toBeVisible();
  await expectNothingLost(page, form(page).getByRole("button", { name: "Salvar" }));
});
