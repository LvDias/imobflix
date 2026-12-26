import { expectAccessible } from "./axe";
import { expect, test } from "./test";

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

      await expectAccessible(page, width);
    });
  }
}

for (const width of [320, 360, 1280]) {
  test(`audit reads finance records with and without the typed text at ${width}px`, async ({ page }) => {
    const entry = { ...records[1], channel: "web", action: "updated", entity: "finance.entry" };
    const data = [
      { ...entry, changes: { description: { changed: true }, amount_cents: [100, 200] } },
      { ...entry, id: records[2].id, changes: { description: ["Texto antigo", "Texto novo"], amount_cents: [100, 300] } },
    ];
    await page.route("**/api/audit-records?**", (route) =>
      route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: 2 } } }),
    );
    await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.goto("/configuracoes/auditoria");
    const closed = page.getByRole("button", { name: /^Ver alterações de Alterou Lançamento/ }).filter({ visible: true });
    await expect(closed).toHaveCount(2);
    await closed.first().click();
    await closed.first().click();
    const panels = page.getByText(/"amount_cents"/).filter({ visible: true });
    await expect(panels).toHaveCount(2);
    await expect(panels.first()).toContainText(/"description": {\s*"changed": true\s*}/);
    await expect(panels.last()).toContainText('"Texto antigo"');
    await expectAccessible(page, width);
  });
}
