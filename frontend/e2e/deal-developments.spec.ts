import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { developmentSummary, inventado, twoBedrooms } from "../features/properties/developments/test-support";
import { dealCounts } from "./deal-counts";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";
import { openRecordRows } from "./record-rows";

test.beforeEach(({ context }) => openRecordRows(context));

type Schemas = components["schemas"];

const at = "2026-12-20T15:00:00Z";
const longName = "Residencial Inventado das Palmeiras Imperiais do Setor Bueno";
const longPlan = "Planta com nome comprido ".repeat(5).slice(0, 120).trim();
const plan = { ...twoBedrooms, name: longPlan };
const store = { ...twoBedrooms, id: "0193e0a0-0000-7000-8000-0000000000a2", name: "Loja", availability: "unavailable" as const, price: null };
const development: Schemas["DevelopmentDto"] = {
  ...inventado,
  name: longName,
  floor_plans: [plan, store],
  price_list: { id: "tabela", starts_on: "2026-11-01", ends_on: "2026-11-30", state: "expired", can_remove: false, saved_at: at },
  price_lists_count: 1,
};
const start: Schemas["DealDto"] = {
  id: "negocio",
  version: 1,
  stage_id: "visita",
  property_title: "Ap na planta",
  value_cents: null,
  assignees: [],
  labels: [],
  is_link_unavailable: false,
  leads: [],
  erasure_request_ids: [],
  missing: { deal: [], contacts: [] },
  parties: [{ contact_id: "bia", name: "Bia Inventada", role: "buyer", is_main: true, whatsapp: "+5562999990000" }],
  is_late: false,
  possible_duplicate: false,
  created_at: at,
  updated_at: at,
};
const card = (n: number, linked_floor_plan_id?: string) => ({
  id: `negocio-${n}`,
  version: 1,
  stage_id: "visita",
  customer: { contact_id: `c-${n}`, name: `Cliente ${n}` },
  linked_floor_plan_id,
  value_cents: 99_999_999_999,
  labels: [],
  assignees: [{ id: "ana", name: "Ana Exemplo" }],
  checklist: { done: 0, total: 0 },
  is_late: false,
  possible_duplicate: false,
  updated_at: at,
});

async function serve(page: Page) {
  let deal = start;
  const permissions = [...(owner.workspace?.permissions ?? []), "property:read", "property:write"];
  const user = { ...owner, properties_enabled: true, can_register_properties: true, developments_enabled: true, workspace: { ...owner.workspace, permissions } };
  await page.route("**/api/**", async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const path = url.pathname.replace("/api/", "");
    const reply = (data: unknown) => route.fulfill({ json: { data } });
    const list = (data: unknown[]) => route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length } } });
    if (path === "me") return reply(user);
    if (path === "deals/negocio") {
      if (request.method() === "PATCH") {
        const { development_id, floor_plan_id } = request.postDataJSON();
        const floor_plan = floor_plan_id ? { id: floor_plan_id, name: longPlan, is_removed: false } : null;
        const current_price = { price_cents: 59_600_000, state: "expired" as const, ends_on: "2026-11-30" };
        const linked = { id: development.id, name: longName, developer_name: "Construtora Exemplo", is_removed: false, floor_plan, current_price };
        deal = { ...deal, version: deal.version + 1, linked_development: development_id ? linked : null };
      }
      return reply(deal);
    }
    if (path === "deals") {
      const rows = url.searchParams.get("development_id") ? [card(1, plan.id), card(2)] : [];
      return route.fulfill({ json: { data: rows, meta: { page: 1, per_page: 20, total: rows.length }, counts: dealCounts(rows) } });
    }
    if (path === "stages") return reply([{ id: "visita", name: "Visita", kind: "open" }]);
    if (path === "developments") return list([developmentSummary({ name: longName })]);
    if (path === `developments/${development.id}`) return reply(development);
    if (path === "developments/price-list-notices") {
      return list([{ development_id: development.id, development_name: longName, ends_on: "2026-11-30", state: "expired" }]);
    }
    if (path.endsWith("/files")) return reply([]);
    if (path.endsWith("/photos")) return route.fulfill({ json: { data: [], meta: { version: 1 } } });
    if (["deals/negocio/checklist", "labels", "contact-documents", "developments/places"].includes(path)) return reply([]);
    if (path.startsWith("finance") || path === "assistant" || path.startsWith("me/")) return route.fallback();
    if (["contacts", "contacts/birthdays", "follow-ups", "members", "developers"].includes(path) || /\/(timeline|history)$/.test(path)) {
      return list([]);
    }
    return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } });
  });
}

const region = (page: Page, name: string) => page.getByRole("region", { name, exact: true });
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });

for (const width of [320, 360, 768, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`a deal of a development has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto("/negocios/negocio");
      await expect(button(page, "Ligar a um imóvel")).toBeVisible();
      await button(page, "Ligar a um empreendimento").press("Enter");
      const sheet = page.getByRole("dialog", { name: "Ligar a um empreendimento" });
      await sheet.getByRole("searchbox").fill("inv");
      await sheet.getByRole("button", { name: new RegExp(longName) }).press("Enter");
      await expect(sheet.getByRole("radio", { name: longPlan })).toBeVisible();
      await sheet.getByRole("button", { name: "Ligar empreendimento" }).press("Enter");
      await expect(sheet.getByText("Escolha a planta ou Ainda não sei.")).toBeVisible();
      await expect(sheet.getByRole("radio", { name: longPlan })).toBeFocused();
      await expectAccessible(page, width);
      await page.keyboard.press("Space");
      await expect(sheet.getByText(/^O valor não foi preenchido: a tabela venceu em 30\/11\/2026\./)).toBeVisible();
      await expectAccessible(page, width);
      await sheet.getByRole("button", { name: "Ligar empreendimento" }).press("Enter");
      await expect(page.getByText("Empreendimento ligado ao negócio.")).toBeVisible();
      const area = region(page, "Imóvel e valores");
      await expect(area.getByText("Na última tabela: R$ 596.000,00, vencida em 30/11/2026.")).toBeVisible();
      await expectAccessible(page, width);

      await area.getByRole("link", { name: longName }).click();
      const deals = region(page, "Negócios");
      await expect(deals.getByText("Planta não escolhida")).toBeVisible();
      await expect(page.locator("main header").getByRole("button", { name: "Criar negócio", exact: true })).toBeVisible();
      await expectAccessible(page, width);
      await button(page, `Criar negócio ${longPlan}`).press("Enter");
      const creating = page.getByRole("dialog", { name: "Novo negócio" });
      await expect(creating.getByLabel("Valor em reais (opcional)")).toHaveValue("");
      await expectAccessible(page, width);

      await page.goto("/");
      await expect(region(page, "Tabelas de preços vencendo ou vencidas (1)").getByRole("link", { name: longName })).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}
