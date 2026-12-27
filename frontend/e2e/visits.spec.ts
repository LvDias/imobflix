import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];

const today = "2026-12-22";
const ana = { id: "0193e0a0-0000-7000-8000-00000000000a", name: "Ana Exemplo" };
const at = "2026-12-20T15:00:00Z";
const flat: Schemas["PropertyDto"] = {
  id: "imovel",
  version: 1,
  code: "IM-0042",
  status: "available",
  title: "Apartamento de 3 quartos no Residencial Inventado, com título bem comprido para caber em duas linhas",
  title_is_manual: true,
  automatic_title: "Apartamento, Centro",
  purpose: "rent",
  category: "apartment",
  state: "GO",
  city: "Goiânia",
  district: "Centro",
  rent_cents: 250_000,
  total_area_unit: "square_meter",
  guarantees: [],
  reference_points: [],
  missing: [],
  can_manage: true,
  has_price_history: false,
  created_at: at,
  updated_at: at,
};
const calling: Schemas["FollowUpDto"] = {
  id: "ligar",
  action: "Ligar para a proprietária",
  due_on: today,
  due_time: null,
  contact: { id: "bia", name: "Bia Inventada", whatsapp: "+5562999990000" },
  deal: null,
  assignee: ana,
};

async function serve(page: Page) {
  await page.clock.setFixedTime(new Date(`${today}T15:00:00Z`));
  const sent: { path: string; body: unknown }[] = [];
  let followUps = [calling];
  const list = (data: unknown[]) => ({ data, meta: { page: 1, per_page: 100, total: data.length } });
  const user: Schemas["CurrentUserDto"] = {
    ...owner,
    properties_enabled: true,
    visits_enabled: true,
    workspace: owner.workspace && { ...owner.workspace, permissions: [...owner.workspace.permissions, "property:read"] },
  };
  await page.route("**/api/me", (route) => route.fulfill({ json: { data: user } }));
  await page.route(/\/api\/members(\?.*)?$/, (route) =>
    route.fulfill({ json: list([{ ...ana, email: null, role: "owner", finance_granted: false, is_current_user: true }]) }),
  );
  await page.route(/\/api\/properties\?.*$/, (route) => route.fulfill({ json: list([flat]) }));
  await page.route(/\/api\/contacts\?.*$/, (route) =>
    route.fulfill({
      json: list([{ id: "bia", name: "Bia Inventada", whatsapp: "+5562999990000", profiles: [], stopped_days: 0, version: 1, created_at: at, updated_at: at }]),
    }),
  );
  await page.route(/\/api\/follow-ups(\/.*)?(\?.*)?$/, (route) => {
    const request = route.request();
    const url = new URL(request.url());
    if (request.method() === "GET") {
      const when = url.searchParams.get("when");
      return route.fulfill({ json: list(when === "late" || when === "next" ? [] : followUps) });
    }
    const body = request.postDataJSON();
    sent.push({ path: `${request.method()} ${url.pathname}`, body });
    if (url.pathname.endsWith("/complete")) {
      const id = url.pathname.split("/").at(-2);
      const [data] = followUps.filter((row) => row.id === id);
      followUps = followUps.filter((row) => row.id !== id);
      return route.fulfill({ json: { data } });
    }
    const data: Schemas["FollowUpDto"] = {
      ...calling,
      id: "visita",
      action: body.action,
      due_on: body.due_on,
      due_time: body.due_time,
      visit: { ...body.visit, property_code: body.visit.property_id && flat.code },
    };
    followUps = [...followUps.filter(({ id }) => id !== "visita"), data];
    return route.fulfill({ status: request.method() === "POST" ? 201 : 200, json: { data } });
  });
  return sent;
}

for (const [width, colorScheme] of [
  [360, "light"],
  [1280, "dark"],
] as const) {
  test(`a visit is scheduled, moved and given its result by keyboard, at ${width}px`, async ({ page }) => {
    const sent = await serve(page);
    await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.goto("/agenda?ver=follow-ups");
    const sheet = page.getByRole("dialog");
    const button = (name: string | RegExp) => page.getByRole("button", { name, exact: true });
    const row = page.getByRole("listitem").filter({ hasText: flat.title });

    await button("Marcar visita").press("Enter");
    await expect(sheet).toHaveAccessibleName("Marcar visita");
    const place = sheet.getByLabel("Imóvel ou lugar");
    await expect(place).toBeFocused();
    await button("Escolher um imóvel cadastrado").press("Enter");
    const search = sheet.getByRole("searchbox", { name: /^Buscar imóvel/ });
    await expect(search).toBeFocused();
    await page.keyboard.type("apartamento");
    await sheet.getByRole("button", { name: /IM-0042/ }).press("Enter");
    await expect(place).toBeFocused();
    await expect(place).toHaveValue(flat.title);
    await expect(sheet.getByText("Imóvel cadastrado: IM-0042")).toBeVisible();
    await sheet.getByRole("group", { name: "Cliente" }).getByRole("searchbox").fill("Bia");
    await sheet.getByRole("button", { name: /^Bia Inventada/ }).press("Enter");
    await sheet.getByRole("button", { name: "Hoje" }).press("Enter");
    await button("Salvar").press("Enter");
    await expect(sheet.getByText("Informe o horário da visita.")).toBeVisible();
    await expect(sheet.getByLabel("Horário")).toBeFocused();
    await expectAccessible(page, width);
    await sheet.getByLabel("Horário").fill("16:00");
    await sheet.getByLabel("Observação (opcional)").fill("Pegar a chave na portaria.");
    await button("Salvar").press("Enter");
    await expect(page.getByText("Visita salva.")).toBeVisible();
    await expect(row).toContainText("Visita");
    await expect(row).toContainText("16:00");
    await expect(row).toContainText("Pegar a chave na portaria.");
    await expect(row.getByRole("link", { name: "Ver imóvel IM-0042" })).toHaveAttribute("href", "/imoveis/imovel");
    await expectAccessible(page, width);

    await row.getByRole("button", { name: /^Editar/ }).press("Enter");
    await expect(sheet).toHaveAccessibleName("Editar visita");
    await sheet.getByLabel("Horário").fill("17:30");
    await expect(button("Cancelar visita")).toBeVisible();
    await expectAccessible(page, width);
    await button("Salvar").press("Enter");
    await expect(row).toContainText("17:30");

    await page.goto("/");
    const home = page.getByRole("region", { name: "Para hoje (2)" });
    await expect(home.getByRole("listitem").first()).toContainText(flat.title);
    await expectAccessible(page, width);
    await home.getByRole("button", { name: `Concluir: Visita: ${flat.title}` }).press("Enter");
    await expect(sheet).toHaveAccessibleName("Como foi a visita?");
    await sheet.getByRole("radio", { name: "Aconteceu", exact: true }).press("Space");
    await sheet.getByLabel("Conte em poucas palavras (opcional)").fill("Gostou da varanda.");
    await expectAccessible(page, width);
    await button("Salvar resultado").press("Enter");
    await expect(page.getByText("Resultado da visita salvo.")).toBeVisible();
    await expect(page.getByRole("region", { name: "Para hoje (1)" })).toBeVisible();

    const visit = { property_id: "imovel", note: "Pegar a chave na portaria." };
    const saved = { action: `Visita: ${flat.title}`, due_on: today, contact_id: "bia", assignee_id: ana.id, visit };
    expect(sent).toEqual([
      { path: "POST /api/follow-ups", body: expect.objectContaining({ ...saved, due_time: "16:00" }) },
      {
        path: "PUT /api/follow-ups/visita",
        body: expect.objectContaining({ ...saved, due_time: "17:30", seen: expect.objectContaining({ ...saved, due_time: "16:00" }) }),
      },
      {
        path: "POST /api/follow-ups/visita/complete",
        body: { visit_outcome: "happened", text: "Gostou da varanda.", seen: expect.objectContaining({ ...saved, due_time: "17:30" }) },
      },
    ]);
  });
}
