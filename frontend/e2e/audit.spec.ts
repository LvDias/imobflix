import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "@playwright/test";

const records = Array.from({ length: 20 }, (_, i) => ({
  id: `0193e0a0-0000-7000-8000-${String(i).padStart(12, "0")}`,
  actor_id: "0193e0a0-aaaa-7000-8000-000000000002",
  channel: i % 3 === 0 ? "system" : "web",
  action: i % 2 === 0 ? "created" : "updated",
  entity: "contact",
  entity_id: "0193e0a0-bbbb-7000-8000-000000000003",
  changes: i % 4 === 0 ? {} : { name: [null, "Cliente Exemplo"] },
  occurred_at: "2026-12-21T17:05:00Z",
}));

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`audit has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await page.route("**/api/audit-records?**", (route) =>
        route.fulfill({ json: { data: records, meta: { page: 1, per_page: 20, total: 45 } } }),
      );
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto("/configuracoes/auditoria");
      await expect(page.getByText("Página 1 de 3 · 45 registros")).toBeVisible();
      await page.getByRole("button", { name: /^Ver alterações/ }).filter({ visible: true }).first().click();

      const results = await new AxeBuilder({ page })
        .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
        .analyze();
      expect(results.violations).toEqual([]);

      const scrollWidth = await page.evaluate(() => document.documentElement.scrollWidth);
      expect(scrollWidth).toBeLessThanOrEqual(width);
    });
  }
}
