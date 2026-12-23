import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, test } from "./test";

type Schemas = components["schemas"];

const header = "Importar extrato, OFX ou CSV";
const importLink = (page: Page) => page.getByRole("main").getByRole("link", { name: "Importar extrato", exact: true });

async function serve(page: Page) {
  let accounts: Schemas["CatalogDto"]["accounts"] = [];
  await page.route("**/api/finance/books/**", (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path.endsWith("/catalog")) {
      const data = { accounts, cards: [], categories: [], subcategories: [], ids_with_entries: [] };
      return route.fulfill({ json: { data } });
    }
    // The button of the header does not wait for the data.
    if (/\/(summary|cash-flow)$/.test(path)) return route.fulfill({ status: 500 });
    if (path.endsWith("/entries")) {
      const totals = { income: 0, expense: 0, investment: 0, redemption: 0, contribution: 0, withdrawal: 0 };
      return route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 }, totals } });
    }
    return route.fallback();
  });
  return { addAccount: () => void (accounts = [{ id: "conta", name: "Conta Exemplo", version: 1 }]) };
}

for (const width of [320, 360, 768, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the ways to the import fit and keep the book at ${width}px ${colorScheme}`, async ({ page }) => {
      const { addAccount } = await serve(page);
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      const shot = async (name: string) => {
        await expectAccessible(page, width);
        if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/${name}-${width}-${colorScheme}.png` });
      };
      const address = "livro=pessoal&ano=2026&mes=9";
      for (const [path, name] of [["", "resumo"], ["/lancamentos", "lancamentos"]]) {
        await page.goto(`/financeiro${path}?${address}`);
        const link = page.getByRole("link", { name: header });
        await expect(link).toHaveAttribute("href", `/financeiro/importar?${address}`);
        const more = page.getByText("Mais ações", { exact: true });
        const [first, second] = [(await link.boundingBox())!, (await more.boundingBox())!];
        expect(first.height).toBe(width < 768 ? 44 : 36);
        if (width >= 360) expect(second.y).toBe(first.y);
        if (width === 360) expect(Math.abs(first.width - second.width)).toBeLessThanOrEqual(1);
        expect(await link.evaluate((one) => one.scrollWidth <= one.clientWidth)).toBe(true);
        if (name === "lancamentos") await expect(importLink(page)).toBeVisible();
        await shot(name);
      }
      await page.getByRole("button", { name: "Mais ações" }).click();
      await expect(page.getByRole("dialog").getByText("Arquivo OFX ou CSV do banco")).toBeVisible();
      await shot("mais-acoes");
      await page.goto(`/financeiro/ajustes?secao=contas&${address}`);
      await expect(page.getByText("Nenhuma conta bancária")).toBeVisible();
      await expect(importLink(page)).toHaveCount(0);
      await shot("ajustes-vazio");
      addAccount();
      await page.reload();
      await expect(importLink(page)).toBeVisible();
      await shot("ajustes");
      await importLink(page).click();
      await expect(page.locator("h1", { hasText: "Importar extrato" })).toBeFocused();
      await expect(page.getByRole("combobox", { name: "Livro" })).toHaveValue("pessoal");
    });
  }
}
