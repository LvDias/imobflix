import type { Page } from "@playwright/test";

import { brandName } from "../lib/brand";
import { expectAccessible } from "./axe";
import { expect, test } from "./test";

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
  await expect(page.locator("html")).toHaveClass(new RegExp(colorScheme));
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    for (const path of ["/", "/configuracoes", "/nao-existe"]) {
      test(`${path} has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
        await open(page, path, width, colorScheme);
        await expectAccessible(page, width);
      });
    }

    test(`audit empty and error states have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      let status = 200;
      await page.route("**/api/audit-records?**", (route) =>
        status === 200
          ? route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 } } })
          : route.fulfill({ status, json: { error: { code: "internal", message: "Erro" } } }),
      );
      await open(page, "/configuracoes/auditoria", width, colorScheme);
      await expect(page.getByText("Nenhum registro ainda")).toBeVisible();
      await expectAccessible(page, width);

      status = 500;
      await page.reload();
      await expect(page.getByRole("button", { name: "Tentar novamente" })).toBeVisible({ timeout: 15_000 });
      await expectAccessible(page, width);
    });
  }
}

test("the Mais sheet has no axe violations at 360px dark", async ({ page }) => {
  await open(page, "/", 360, "dark");
  await page.getByRole("button", { name: "Mais", exact: true }).click();
  await expect(page.getByRole("dialog", { name: "Mais opções" })).toBeVisible();
  await expectAccessible(page, 360);
});

// Only the built site loads ahead: with `pnpm dev` this one does not pass.
test("Financeiro is not loaded with the menu, and its item says that it is loading", async ({ page }) => {
  const asked: string[] = [];
  page.on("request", (request) => asked.push(new URL(request.url()).pathname));
  await open(page, "/", 1280);
  for (const path of ["/clientes", "/agenda", "/configuracoes"]) {
    await expect.poll(() => asked.some((each) => each.startsWith(path))).toBe(true);
  }
  await page.waitForLoadState("networkidle");
  expect(asked.filter((path) => /^\/financeiro(\.|$)/.test(path))).toEqual([]);

  let answer = () => {};
  const answered = new Promise<void>((resolve) => (answer = resolve));
  await page.route(/\/financeiro\?.*_rsc/, async (route) => {
    await answered;
    await route.continue();
  });
  const nav = page.getByRole("navigation", { name: "Principal" });
  await nav.getByRole("link", { name: "Financeiro" }).click();
  await expect(nav.getByRole("link", { name: "Financeiro, carregando" })).toBeVisible();
  answer();
  await expect(page).toHaveURL(/\/financeiro(\?|$)/);
  await expect(nav.getByRole("link", { name: "carregando" })).toHaveCount(0);
});

test.describe("desktop keyboard", () => {
  test("skip link, brand and sidebar come first in tab order and the skip link jumps to main", async ({ page }) => {
    await open(page, "/", 1280);
    await expect(page.getByRole("navigation", { name: "Principal" })).toHaveCount(1);

    await page.keyboard.press("Tab");
    const skip = page.getByRole("link", { name: "Pular para o conteúdo" });
    await expect(skip).toBeFocused();
    await expect(skip).toBeInViewport();

    const order = [brandName, "Início", "Clientes", "Negócios", "Agenda", "Financeiro", "Afiliados", "Publicações", "Configurações"];
    for (const name of order) {
      await page.keyboard.press("Tab");
      await expect(page.getByRole("link", { name, exact: true }).filter({ visible: true })).toBeFocused();
    }

    for (let i = 0; i < order.length; i++) await page.keyboard.press("Shift+Tab");
    await expect(skip).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page.locator("main#conteudo")).toBeFocused();
  });

  test("Enter on a sidebar link navigates, marks it current and focuses the page h1", async ({ page }) => {
    await open(page, "/", 1280);
    const nav = page.getByRole("navigation", { name: "Principal" });
    await nav.getByRole("link", { name: "Clientes" }).focus();
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/\/clientes$/);
    await expect(page).toHaveTitle(`Clientes · ${brandName}`);
    await expect(page.getByRole("heading", { level: 1, name: "Clientes" })).toBeFocused();
    await expect(nav.getByRole("link", { name: "Clientes" })).toHaveAttribute("aria-current", "page");
    await expect(page.getByText("Nenhum cliente ainda").filter({ visible: true })).toBeVisible();
  });

  test("Configurações lists Auditoria and keyboard reaches the audit page with its title", async ({ page }) => {
    await page.route("**/api/audit-records?**", (route) =>
      route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 } } }),
    );
    await open(page, "/configuracoes", 1280);
    await page.getByRole("main").getByRole("link", { name: /Auditoria/ }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("heading", { level: 1, name: "Auditoria" })).toBeFocused();
    await expect(page).toHaveTitle(`Auditoria · ${brandName}`);
    await expect(page.getByRole("link", { name: "Configurações", exact: true }).filter({ visible: true }).first()).toHaveAttribute("aria-current", "page");
  });
});

test.describe("mobile keyboard", () => {
  test("bottom bar shows four items plus Mais and Enter navigates", async ({ page }) => {
    await open(page, "/", 360);
    const nav = page.getByRole("navigation", { name: "Principal" });
    await expect(nav).toHaveCount(1);
    await expect(nav.getByRole("link")).toHaveText(["Início", "Clientes", "Negócios", "Financeiro"]);
    await nav.getByRole("link", { name: "Clientes" }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("heading", { level: 1, name: "Clientes" })).toBeFocused();
    await expect(nav.getByRole("link", { name: "Clientes" })).toHaveAttribute("aria-current", "page");
  });

  test("Mais traps focus, closes on Escape and returns focus", async ({ page }) => {
    await open(page, "/", 360);
    const more = page.locator("[data-slot=sheet-trigger]");
    await expect(more).toHaveAttribute("aria-haspopup", "dialog");
    await expect(more).toHaveAttribute("aria-expanded", "false");
    await more.focus();
    await page.keyboard.press("Enter");

    const sheet = page.getByRole("dialog", { name: "Mais opções" });
    await expect(sheet).toBeVisible();
    await expect(more).toHaveAttribute("aria-expanded", "true");
    for (let i = 0; i < 8; i++) {
      await page.keyboard.press("Tab");
      expect(await sheet.evaluate((el) => el.contains(document.activeElement))).toBe(true);
    }

    await page.keyboard.press("Escape");
    await expect(sheet).toBeHidden();
    await expect(more).toBeFocused();
  });

  test("choosing the page that is open in Mais closes the sheet and returns focus", async ({ page }) => {
    await open(page, "/configuracoes", 360);
    const more = page.locator("[data-slot=sheet-trigger]");
    await more.click();
    const sheet = page.getByRole("dialog", { name: "Mais opções" });
    await sheet.getByRole("link", { name: "Configurações" }).click();
    await expect(sheet).toBeHidden();
    await expect(page).toHaveURL(/\/configuracoes$/);
    await expect(more).toBeFocused();
  });

  test("choosing an item in Mais closes the sheet, navigates and marks Mais active", async ({ page }) => {
    await open(page, "/", 360);
    await page.getByRole("button", { name: "Mais", exact: true }).click();
    const sheet = page.getByRole("dialog", { name: "Mais opções" });
    await expect(sheet.getByRole("link")).toHaveText(["Agenda", "Afiliados", "Publicações", "Configurações"]);
    await sheet.getByRole("link", { name: "Agenda" }).focus();
    await page.keyboard.press("Enter");
    await expect(sheet).toBeHidden();
    await expect(page).toHaveURL(/\/agenda(\?|$)/);
    await expect(page.getByRole("heading", { level: 1, name: "Agenda" })).toBeFocused();
    await expect(page.getByRole("button", { name: "Mais", exact: true })).toHaveClass(/font-semibold/);
  });
});
