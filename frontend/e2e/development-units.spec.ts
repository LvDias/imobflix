import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { inventado, reservedUnit, twoBedrooms, unit101 } from "../features/properties/developments/test-support";
import { expectAccessible } from "./axe";
import { dealCounts } from "./deal-counts";
import { expectNothingLost, largeText } from "./large-text";
import { openRecordRows } from "./record-rows";
import { expect, owner, test } from "./test";

test.beforeEach(({ context }) => openRecordRows(context));

type Schemas = components["schemas"];
type Unit = Schemas["UnitDto"];

const at = "2026-12-20T15:00:00Z";
const ends_at = "2099-01-05T17:00:00Z";
const longName = "Residencial Inventado das Palmeiras Imperiais do Setor Bueno";
const development: Schemas["DevelopmentDto"] = { ...inventado, name: longName, registration_number: null, floor_plans: [twoBedrooms] };
const longBlock = "Torre das Palmeiras Imperiais do Setor Bueno 123";
const reservation = { ends_at, is_deal_open: true, deal_id: "outro" };
// Three pages of them, with each situation on the first.
const manyUnits = (): Unit[] =>
  Array.from({ length: 45 }, (_, index) => ({
    ...unit101,
    id: `0193e0a0-0000-7000-8000-${String(index).padStart(12, "0")}`,
    number: String(101 + index),
    ...(index === 0 && { block: longBlock, number: "N".repeat(50), price_cents: 99_999_999_999 }),
    ...(index === 1 && { situation: "reserved" as const, reservation }),
    ...(index === 2 && { situation: "expired" as const, reservation }),
    ...(index === 3 && { situation: "deal_ended" as const, reservation: { ends_at, is_deal_open: false, deal_id: null } }),
    ...(index === 4 && { situation: "sold" as const }),
  }));
const deal: Schemas["DealDto"] = {
  id: "negocio",
  version: 1,
  stage_id: "visita",
  property_title: longName,
  value_cents: 59_600_000,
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

async function serve(page: Page, enabled = true) {
  let units = manyUnits();
  let unit_id: string | null = null;
  const asked: string[] = [];
  const permissions = [...(owner.workspace?.permissions ?? []), "property:read", "property:write", "property:manage"];
  const user = {
    ...owner,
    properties_enabled: true,
    can_register_properties: true,
    developments_enabled: true,
    development_units_enabled: enabled,
    workspace: { ...owner.workspace, permissions },
  };
  await page.route("**/api/**", async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const path = url.pathname.replace("/api/", "");
    const method = request.method();
    const reply = (data: unknown) => route.fulfill({ json: { data } });
    const list = (rows: unknown[], total = rows.length) =>
      route.fulfill({ json: { data: rows, meta: { page: Number(url.searchParams.get("page") ?? 1), per_page: Number(url.searchParams.get("per_page") ?? 20), total } } });
    if (path.includes("/units") || path.endsWith("reservation-notices")) asked.push(path);
    if (path === "me") return reply(user);
    if (path === "deals/negocio") {
      if (method === "PATCH") unit_id = request.postDataJSON().unit_id;
      const floor_plan = { id: twoBedrooms.id, name: twoBedrooms.name, is_removed: false };
      const linked = { id: development.id, name: longName, developer_name: "Construtora Exemplo", is_removed: false, floor_plan, current_price: null, unit_id };
      return reply({ ...deal, linked_development: linked });
    }
    if (path === "deals") return route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 }, counts: dealCounts([]) } });
    if (path === "stages") return reply([{ id: "visita", name: "Visita", kind: "open" }]);
    if (path === "developments/reservation-notices") {
      return list([reservedUnit("outro", { block: longBlock, situation: "expired" })].map((unit) => ({ development_name: longName, unit })));
    }
    if (path === `developments/${development.id}`) return reply(development);
    if (path === `developments/${development.id}/units`) {
      if (url.searchParams.get("removed") === "true") return list([{ ...unit101, block: longBlock, is_removed: true }]);
      const [from, size] = [Number(url.searchParams.get("page") ?? 1) - 1, Number(url.searchParams.get("per_page") ?? 20)];
      return list(units.slice(from * size, (from + 1) * size), units.length);
    }
    const [, id, action] = /\/units\/([^/]+)(?:\/(\w+))?$/.exec(path) ?? [];
    const unit = units.find((one) => one.id === id);
    if (unit && action === "history") {
      const by = { changed_at: at, changed_by: { name: "Ana Exemplo" } };
      return list([{ kind: "renewed", from_ends_at: at, to_ends_at: ends_at, ...by }, { kind: "added", from_ends_at: null, to_ends_at: null, ...by }]);
    }
    if (unit) {
      let now = unit;
      if (action === "reservation" && method === "POST") {
        now = { ...unit, version: 5, situation: "reserved", reservation: { ends_at: request.postDataJSON().ends_at, is_deal_open: true, deal_id: "negocio" } };
      }
      if (action === "reservation" && method === "DELETE") now = { ...unit, version: 6, situation: "available", reservation: null };
      units = units.map((one) => (one.id === id ? now : one));
      return reply(now);
    }
    if (path.endsWith("/files")) return reply([]);
    if (path.endsWith("/photos")) return route.fulfill({ json: { data: [], meta: { version: 1 } } });
    if (["deals/negocio/checklist", "labels", "contact-documents", "developments/places"].includes(path)) return reply([]);
    if (path.startsWith("finance") || path === "assistant" || path.startsWith("me/")) return route.fallback();
    if (["contacts", "contacts/birthdays", "follow-ups", "members", "developers", "developments/price-list-notices"].includes(path) || /\/(timeline|history)$/.test(path)) {
      return list([]);
    }
    return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } });
  });
  return asked;
}

const region = (page: Page, name: string) => page.getByRole("region", { name, exact: true });

for (const width of [320, 360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the units of a development have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto(`/imoveis/empreendimentos/${development.id}`);
      const area = region(page, "Unidades");
      await expect(area.getByText("Página 1 de 3 · 45 registros")).toBeVisible();
      for (const text of ["Reservada", "Reserva vencida", "Vendida", "O negócio desta reserva não está mais aberto."]) {
        await expect(area.getByText(text, { exact: true }).first()).toBeVisible();
      }
      await area.getByRole("button", { name: /^Mais ações/ }).first().click();
      await area.getByRole("button", { name: "Unidades removidas" }).click();
      await expect(area.getByRole("button", { name: /^Restaurar/ })).toBeVisible();
      await expectAccessible(page, width);

      await area.getByRole("button", { name: /^Histórico/ }).click();
      const history = page.getByRole("dialog", { name: /^Histórico: / });
      await expect(history.getByText(/^Reserva renovada: de /)).toBeVisible();
      await expectAccessible(page, width);
      await page.keyboard.press("Escape");
      await expect(history).toBeHidden();

      await area.getByRole("button", { name: "Adicionar unidade" }).click();
      const adding = page.getByRole("dialog", { name: "Adicionar unidade" });
      await adding.getByRole("button", { name: "Salvar" }).click();
      await expect(adding.getByText("Informe o número da unidade.")).toBeVisible();
      await expectAccessible(page, width);
      await page.keyboard.press("Escape");
      await expect(adding).toBeHidden();

      await area.getByRole("button", { name: "Próxima" }).click();
      await expect(area.getByText("Página 2 de 3 · 45 registros")).toBeVisible();
      await expect(area.getByRole("heading", { name: "Unidades", exact: true })).toBeFocused();
    });

    test(`a unit of a deal and its notice have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto("/negocios/negocio");
      const area = region(page, "Imóvel e valores");
      await expect(area.getByText("Unidade não escolhida.")).toBeVisible();
      await area.getByRole("button", { name: "Escolher unidade" }).click();
      const choosing = page.getByRole("dialog", { name: "Escolher unidade" });
      await expect(choosing.getByRole("radio")).toHaveCount(46);
      await expect(choosing.getByRole("radio", { name: /Unidade 105/ })).toBeDisabled();
      await expectAccessible(page, width);
      await choosing.getByRole("radio", { name: /Unidade 110/ }).click();
      await choosing.getByRole("button", { name: "Salvar" }).click();
      await area.getByRole("button", { name: "Reservar Bloco A · Unidade 110" }).click();
      const reserving = page.getByRole("dialog", { name: "Reservar unidade" });
      await reserving.getByRole("button", { name: "Salvar" }).click();
      await expect(reserving.getByText("Informe o dia e a hora.")).toBeVisible();
      await expect(reserving.getByText("Confirme que você já conferiu a reserva com a construtora.")).toBeVisible();
      await expectAccessible(page, width);

      await page.goto("/");
      const notice = region(page, "Reservas para responder (1)");
      await expect(notice.getByText("Venceu em 05/01/2027 às 14:00")).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

test("a unit is chosen, reserved and released with the keyboard alone", async ({ page }) => {
  await serve(page);
  await page.goto("/negocios/negocio");
  const area = region(page, "Imóvel e valores");
  await area.getByRole("button", { name: "Escolher unidade" }).press("Enter");
  const choosing = page.getByRole("dialog", { name: "Escolher unidade" });
  await choosing.getByRole("radio", { name: /Unidade 110/ }).press("Space");
  await choosing.getByRole("button", { name: "Salvar" }).press("Enter");
  await expect(choosing).toBeHidden();
  await expect(area.getByRole("button", { name: "Trocar unidade" })).toBeFocused();

  await area.getByRole("button", { name: /^Reservar/ }).press("Enter");
  const reserving = page.getByRole("dialog", { name: "Reservar unidade" });
  await reserving.getByLabel("Reservada até").fill("2099-01-05");
  await reserving.getByLabel("Hora").fill("14:00");
  await reserving.getByRole("checkbox").press("Space");
  await reserving.getByRole("button", { name: "Salvar" }).press("Enter");
  await expect(area.getByText("Até 05/01/2099 às 14:00")).toBeVisible();

  await area.getByRole("button", { name: /^Liberar/ }).press("Enter");
  const question = page.getByRole("alertdialog", { name: "Liberar a reserva?" });
  await question.getByRole("button", { name: "Liberar" }).press("Enter");
  await expect(area.getByText("Disponível")).toBeVisible();
  await expect(area.getByText("Bloco A · Unidade 110", { exact: true }).first()).toBeFocused();
});

test("the units fit with the text of the browser at 200%, at 320px", async ({ page }) => {
  await largeText(page);
  await serve(page);
  await page.goto(`/imoveis/empreendimentos/${development.id}`);
  const area = region(page, "Unidades");
  await area.getByRole("button", { name: /^Mais ações/ }).first().click();
  await expectNothingLost(page);
  await area.getByRole("button", { name: /^Renovar/ }).first().click();
  const renewing = page.getByRole("dialog", { name: "Renovar reserva" });
  await expectNothingLost(page, renewing.getByRole("button", { name: "Salvar" }));

  await page.goto("/negocios/negocio");
  await region(page, "Imóvel e valores").getByRole("button", { name: "Escolher unidade" }).click();
  const choosing = page.getByRole("dialog", { name: "Escolher unidade" });
  await expect(choosing.getByRole("radio")).toHaveCount(46);
  await expectNothingLost(page, choosing.getByRole("button", { name: "Salvar" }));
});

test("without the switch nothing of the units shows, and nothing asks for them", async ({ page }) => {
  const asked = await serve(page, false);
  await page.goto(`/imoveis/empreendimentos/${development.id}`);
  await expect(region(page, "Plantas e preços")).toBeVisible();
  await expect(region(page, "Unidades")).toHaveCount(0);
  await page.goto("/negocios/negocio");
  await expect(region(page, "Imóvel e valores").getByText("Empreendimento cadastrado")).toBeVisible();
  await expect(page.getByText("Unidade não escolhida.")).toHaveCount(0);
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  expect(asked).toEqual([]);
});
