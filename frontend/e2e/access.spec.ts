import type { Page } from "@playwright/test";

import { brandName } from "../lib/brand";
import { expectAccessible } from "./axe";
import { allowClipboard } from "./clipboard";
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
    for (const path of ["/termos", "/privacidade", "/termos/0.1"]) {
      test(`${path} has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
        await open(page, path, width, colorScheme);
        await expectAccessible(page, width);
      });
    }

    test(`shared components have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await open(page, "/componentes", width, colorScheme);
      await expectAccessible(page, width);

      await page.getByLabel("Senha", { exact: true }).fill("senhalonga1");
      await page.getByRole("button", { name: "Continuar" }).click();
      await expect(page.getByLabel("Senha", { exact: true })).toHaveAttribute("aria-invalid", "true");
      await page.getByRole("button", { name: "Simular envio" }).click();
      await page.getByRole("button", { name: "Reenviar código" }).click();
      await expect(page.getByText(/^Reenviar em 0:/)).toBeVisible();
      await expectAccessible(page, width);

      await page.getByRole("button", { name: "Remover da conta" }).click();
      await expect(page.getByRole("alertdialog")).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

test("legal pages show no app navigation, link to each other and set their titles", async ({ page }) => {
  await open(page, "/termos", 1280);
  await expect(page).toHaveTitle(`Termos de uso · ${brandName}`);
  await expect(page.getByRole("navigation")).toHaveCount(0);
  await expect(page.getByRole("banner")).toHaveCount(1);
  await expect(page.getByRole("link", { name: brandName })).toHaveAttribute("href", "/entrar");
  await page.getByRole("link", { name: "Política de privacidade" }).click();
  await expect(page).toHaveTitle(`Política de privacidade · ${brandName}`);
  await expect(page.getByRole("heading", { level: 1, name: "Política de privacidade" })).toBeFocused();
});

test("each version of the legal texts has its address, and leads to the one in force", async ({ page }) => {
  await open(page, "/privacidade/0.1", 360);
  await expect(page).toHaveTitle(`Política de privacidade · ${brandName}`);
  await expect(page.getByText("Versão 0.1, de 21 de dezembro de 2026.")).toBeVisible();
  await page.getByRole("link", { name: "Ver a versão em vigor" }).click();
  await expect(page).toHaveURL("/privacidade");
  await page.goto("/termos/9.9");
  await expect(page.getByRole("heading", { level: 1, name: "Termos de uso" })).toHaveCount(0);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
});

test("access layout has no card at 360px and a max-w-md card 64px from the top at 1280px", async ({ page }) => {
  await open(page, "/componentes", 360);
  const main = page.getByRole("main");
  await expect(main).toHaveCSS("border-top-width", "0px");
  expect((await main.boundingBox())?.width).toBe(360);
  expect((await page.getByRole("button", { name: "Continuar" }).boundingBox())?.height).toBe(44);

  await open(page, "/componentes", 1280);
  await expect(main).toHaveCSS("border-top-width", "1px");
  expect(await main.boundingBox()).toMatchObject({ x: 416, y: 64, width: 448 });
  await expect(page.getByRole("navigation")).toHaveCount(0);
});

test("fields and dialog work with the keyboard at 360px", async ({ page }) => {
  await open(page, "/componentes", 360);
  await page.getByLabel("Celular com DDD").pressSequentially("11912345678");
  await expect(page.getByLabel("Celular com DDD")).toHaveValue("(11) 91234-5678");
  await page.keyboard.press("Tab");
  await expect(page.getByLabel("Senha", { exact: true })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Mostrar senha" })).toBeFocused();
  await expect(page.getByRole("button", { name: "Mostrar senha" })).toHaveCSS("outline-style", "solid");

  await page.getByRole("button", { name: "Remover da conta" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Cancelar" })).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alertdialog")).toBeHidden();
  await expect(page.getByRole("heading", { level: 2, name: "Ações" })).toBeFocused();
});

test("Configurações shows every row to the owner and a full-width Sair at 360px", async ({ page }) => {
  await page.route("**/api/sign-out", async (route) => {
    await page.route("**/api/me", (me) => me.fulfill({ status: 401, json: { error: { code: "unauthorized", message: "Entre" } } }));
    await page.route("**/api/sessions/refresh", (refresh) => refresh.fulfill({ status: 401 }));
    await route.fulfill({ status: 204 });
  });
  await open(page, "/configuracoes", 360);
  const main = page.getByRole("main");
  await expect(main.getByRole("link")).toHaveCount(7);
  const box = await main.getByRole("button", { name: "Sair" }).boundingBox();
  expect(box).toMatchObject({ height: 44, width: 328 });
  await main.getByRole("button", { name: "Sair" }).click();
  await expect(page).toHaveURL(/\/entrar$/);
});

test("code and phone fields accept a paste from the clipboard at 360px", async ({ page, context }) => {
  await allowClipboard(context);
  await open(page, "/componentes", 360);
  for (const [label, copied, value] of [
    ["Código do celular", "123 456", "123456"],
    ["Celular com DDD", "+55 11 91234-5678", "(11) 91234-5678"],
  ]) {
    await page.evaluate((text) => navigator.clipboard.writeText(text), copied);
    await page.getByLabel(label).focus();
    await page.keyboard.press("ControlOrMeta+V");
    await expect(page.getByLabel(label)).toHaveValue(value);
  }
});

test("Esc closes the confirm dialog and returns focus to its trigger at 360px", async ({ page }) => {
  await open(page, "/componentes", 360);
  const trigger = page.getByRole("button", { name: "Remover da conta" });
  await trigger.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alertdialog")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("alertdialog")).toBeHidden();
  await expect(trigger).toBeFocused();
});
