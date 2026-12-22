import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";

import { brandName } from "../lib/brand";
import type { components } from "../lib/api/schema";
import { expect, test } from "./test";

type Subscription = components["schemas"]["SubscriptionDto"];

const active: Subscription = {
  status: "active",
  plan: { name: "Plano Exemplo", published_properties_limit: null, received_leads_limit: null },
  usage: { period: "2026-12", published_properties: 0, received_leads: 0 },
};
const preparing: Subscription = { ...active, status: "preparing", plan: null };

async function expectAccessible(page: Page, width: number) {
  const results = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
    .analyze();
  expect(results.violations).toEqual([]);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`plan states have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      let data = preparing;
      let status = 200;
      await page.route("**/api/subscription", (route) =>
        status === 200
          ? route.fulfill({ json: { data } })
          : route.fulfill({ status, json: { error: { code: "forbidden", message: "Erro" } } }),
      );
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto("/configuracoes/plano");
      await expect(page.getByText("Estamos preparando seu plano.")).toBeVisible();
      await expectAccessible(page, width);

      data = active;
      await page.getByRole("button", { name: "Atualizar" }).focus();
      await page.keyboard.press("Enter");
      await expect(page.getByRole("heading", { name: "Seu plano" })).toBeFocused();
      await expect(page.getByRole("heading", { name: "Uso em dezembro de 2026" })).toBeVisible();
      await expectAccessible(page, width);

      const properties = await page.getByText("Imóveis publicados").boundingBox();
      const leads = await page.getByText("Leads recebidos").boundingBox();
      expect(leads?.y === properties?.y).toBe(width === 1280);

      status = 403;
      await page.reload();
      await expect(page.getByText("Acesso não permitido")).toBeVisible();
      await expectAccessible(page, width);

      status = 500;
      await page.reload();
      await expect(page.getByRole("button", { name: "Tentar novamente" })).toBeVisible({ timeout: 15_000 });
      await expectAccessible(page, width);
    });
  }
}

test("Configurações leads to Plano e uso by keyboard and back", async ({ page }) => {
  await page.route("**/api/subscription", (route) => route.fulfill({ json: { data: active } }));
  await page.goto("/configuracoes");
  const main = page.getByRole("main");
  await main.getByRole("link", { name: /Plano e uso/ }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 1, name: "Plano e uso" })).toBeFocused();
  await expect(page).toHaveTitle(`Plano e uso · ${brandName}`);
  await main.getByRole("link", { name: "Configurações" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 1, name: "Configurações" })).toBeFocused();
});
