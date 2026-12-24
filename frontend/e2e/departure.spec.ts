import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];

const longName = "Bia Inventada de Souza Exemplo ".repeat(4).trim();
const property = "Apartamento Exemplo ".repeat(10).trim();
const member = { id: "membro-caio", name: "Caio Teste" };
const preview: Schemas["DeparturePreviewDto"] = {
  version: "marca",
  goes: { customers: 21, deals: 8 },
  held: { customers: 1, deals: 2 },
  stays: { customers: 5, deals: 0 },
  held_until: "2099-03-23",
  hold_days: 90,
  documents_kept_until: null,
  attended_by_colleagues: 2,
  removed_customers: 1,
  held_deals: [
    {
      id: "retido",
      property_title: property,
      is_seen: true,
      contact: { id: "bia", name: longName },
      customer_is_mine: true,
      reasons: [{ reason: "proposal", recorded_on: "2026-12-10", ended_on: "2026-12-20", ended_as: "withdrawn" }],
    },
    {
      id: "oculto",
      property_title: null,
      is_seen: false,
      contact: null,
      customer_is_mine: false,
      reasons: [{ reason: "documentation", recorded_on: "2026-12-11", ended_on: null, ended_as: null }],
    },
  ],
  held_customers: [
    { id: "bia", name: longName, other_deals: [{ id: "outro", property_title: null }], other_deals_total: 1 },
  ],
  held_customers_total: 1,
  contestable_deals: [
    { id: "perdido", property_title: "Casa Exemplo", is_seen: true, contact: null, reason: "lost", happened_on: "2026-12-18" },
  ],
  contestable_total: 1,
  member: null,
  ownership_reviews: null,
};
const customer: Schemas["DepartureCustomerDto"] = {
  id: "bia",
  name: longName,
  deals: 2,
  closed_deals: [{ property_title: property, closed_on: "2026-11-05" }],
  closed_deals_total: 1,
};
const parts: Schemas["DepartureCustomerDetailDto"] = {
  agency_copy_days: 30,
  goes: [
    { field: "rg", document: null, changed_on: "2026-12-15", is_my_value: true },
    {
      field: null,
      document: { id: "arquivo", name: `${"documento-".repeat(15)}.pdf`, kind: "identity" },
      changed_on: null,
      is_my_value: true,
    },
  ],
  stays: [{ field: "profession", document: null, reason: "recorded_by_the_agency" }],
  has_mixed_deal: true,
};

async function serve(page: Page, role: Schemas["RoleDto"]) {
  await page.route("**/api/me", (route) =>
    route.fulfill({
      json: {
        data: {
          ...owner,
          workspaces: owner.workspaces?.map((account) => ({ ...account, kind: "agency", role })),
          workspace: owner.workspace && { ...owner.workspace, role },
        },
      },
    }),
  );
  await page.route("**/api/departure-preview**", (route) =>
    route.fulfill({
      json: {
        data: new URL(route.request().url()).searchParams.has("member_id")
          ? { ...preview, member, ownership_reviews: { total: 3, repeated: 1 } }
          : preview,
      },
    }),
  );
  await page.route("**/api/departure-preview/customers?*", (route) =>
    route.fulfill({ json: { data: [customer], meta: { page: 1, per_page: 20, total: 21 } } }),
  );
  await page.route("**/api/departure-preview/customers/bia", (route) => route.fulfill({ json: { data: parts } }));
}

const shot = (page: Page, file: string) =>
  process.env.SHOTS ? page.screenshot({ path: `${process.env.SHOTS}/${file}.png`, fullPage: true }) : undefined;

for (const width of [320, 360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test.describe(`${width} px, ${colorScheme}`, () => {
      test.beforeEach(async ({ page }) => {
        await page.setViewportSize({ width, height: 800 });
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      });

      test("a person sees what goes and what stays, and nothing is sent", async ({ page }) => {
        const sent: string[] = [];
        page.on("request", (request) => request.method() !== "GET" && sent.push(request.url()));
        await serve(page, "admin");
        await page.goto("/configuracoes/membros/sair");
        await expect(page.getByText("21 clientes e 8 negócios que você vê")).toBeVisible();
        await expect(page.getByText("Negócio que você não acompanha mais")).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `sair-${width}-${colorScheme}`);
        const opener = page.getByRole("button", { name: /^Ver o que vai e o que fica de/ });
        await opener.click();
        const sheet = page.getByRole("dialog", { name: "O que vai e o que fica" });
        await expect(sheet.getByText(/^Pode haver outros dados que você não via/)).toBeVisible();
        await expect(sheet.getByText(/é apagado depois de 30 dias da saída do cliente/)).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `sair-cliente-${width}-${colorScheme}`);
        await page.keyboard.press("Escape");
        await expect(opener).toBeFocused();
        expect(sent).toEqual([]);
      });

      test("the owner sees what leaves with a person", async ({ page }) => {
        await serve(page, "owner");
        await page.goto(`/configuracoes/membros/${member.id}/remover`);
        await expect(page.getByRole("heading", { level: 1, name: "Remover Caio Teste" })).toBeVisible();
        await expect(page.getByText("21 clientes e 8 negócios", { exact: true })).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `remover-${width}-${colorScheme}`);
      });
    });
  }
}
