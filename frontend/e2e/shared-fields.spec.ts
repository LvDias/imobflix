import type { Locator, Page } from "@playwright/test";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";

async function openSheet(page: Page, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 640 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto("/componentes");
  const sheet = page.getByRole("dialog", { name: "Novo negócio" });
  await expect(async () => {
    await page.getByRole("button", { name: "Abrir formulário" }).click({ timeout: 1000 });
    await expect(sheet).toBeVisible({ timeout: 1000 });
  }).toPass();
  return sheet;
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`money, date and phone fields in a sheet have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      const sheet = await openSheet(page, width, colorScheme);
      await expectAccessible(page, width);
      await sheet.getByRole("button", { name: "Salvar" }).click();
      await expect(sheet.getByText("Informe um WhatsApp válido.")).toBeVisible();
      await expectAccessible(page, width);

      const box = await sheet.boundingBox();
      expect(box?.width).toBe(width === 360 ? 360 : 480);
      expect(box?.height).toBeLessThanOrEqual(640);
      await sheet.getByLabel("Horário (opcional)").focus();
      await expect(sheet.getByRole("heading", { name: "Novo negócio" })).toBeInViewport({ ratio: 1 });
      await expect(sheet.getByRole("button", { name: "Salvar" })).toBeInViewport({ ratio: 1 });
      await expect(sheet.getByRole("button", { name: "Cancelar" })).toBeInViewport({ ratio: 1 });

      await sheet.getByLabel("Valor em reais").fill("1234");
      await page.keyboard.press("Escape");
      await expect(page.getByRole("alertdialog", { name: "Descartar o que você digitou?" })).toBeVisible();
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Continuar editando" }).click();
      await expect(sheet.getByLabel("Valor em reais")).toBeFocused();
    });

    test(`a page without permission has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await page.route("**/api/me", (route) =>
        route.fulfill({
          json: { data: { ...owner, workspace: { id: "conta", role: "finance", permissions: ["finance:access"] } } },
        }),
      );
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto("/clientes");
      await expect(page.getByText("Você não tem permissão para ver esta página.")).toBeVisible();
      const nav = page.getByRole("navigation", { name: "Principal" });
      await expect(nav.getByRole("link", { name: "Financeiro" })).toBeVisible();
      await expect(nav.getByRole("link", { name: "Clientes" })).toHaveCount(0);
      await expect(nav.getByRole("link", { name: "Negócios" })).toHaveCount(0);
      await expectAccessible(page, width);
    });
  }
}

test("the fields work by keyboard at 360px", async ({ page }) => {
  const sheet = await openSheet(page, 360);
  await sheet.getByLabel("WhatsApp").pressSequentially("62999990000");
  await expect(sheet.getByLabel("WhatsApp")).toHaveValue("(62) 99999-0000");
  await page.keyboard.press("Tab");
  await page.keyboard.type("1234");
  await expect(sheet.getByLabel("Valor em reais")).toHaveValue("1234");
  await page.keyboard.press("Tab");
  await expect(sheet.getByLabel("Valor em reais")).toHaveValue("1.234,00");
  await expect(sheet.getByLabel("Data", { exact: true })).toBeFocused();
  await sheet.getByRole("button", { name: "Hoje" }).focus();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(sheet.getByRole("button", { name: "Amanhã" })).toHaveAttribute("aria-pressed", "true");
});

test("a tap outside closes a clean sheet at once and asks when something was typed", async ({ page }) => {
  const sheet = await openSheet(page, 1280);
  const trigger = page.getByRole("button", { name: "Abrir formulário" });
  await page.mouse.click(100, 300);
  await expect(sheet).toBeHidden();
  await expect(trigger).toBeFocused();

  await trigger.click();
  await sheet.getByLabel("Valor em reais").fill("1234");
  await page.mouse.click(100, 300);
  await page.getByRole("alertdialog").getByRole("button", { name: "Descartar" }).click();
  await expect(sheet).toBeHidden();
  await expect(trigger).toBeFocused();
  await trigger.click();
  await expect(sheet.getByLabel("Valor em reais")).toHaveValue("");
});

test("a half-erased date is refused, not taken as empty", async ({ page }) => {
  const sheet = await openSheet(page, 1280);
  const date = sheet.getByLabel("Data", { exact: true });
  await date.focus();
  await page.keyboard.press("Backspace");
  await sheet.getByRole("button", { name: "Salvar" }).click();
  await expect(sheet.getByText("Informe uma data válida.")).toBeVisible();
  await sheet.getByRole("button", { name: "Hoje" }).click();
  await expect(sheet.getByText("Informe uma data válida.")).toHaveCount(0);
  await expect(date).toHaveValue(/^\d{4}-\d{2}-\d{2}$/);
});

// Only an imitation of the iPhone, where the keyboard covers the page and only the visual viewport gets smaller.
for (const { name, size, area } of [
  { name: "at 360px", size: { width: 360, height: 560 }, area: { height: 250, offsetTop: 100 } },
  { name: "at 360px turned on its side", size: { width: 740, height: 360 }, area: { height: 150, offsetTop: 40 } },
  { name: "at 360px of height, beside the page", size: { width: 900, height: 360 }, area: { height: 150, offsetTop: 40 } },
]) {
  test(`the keyboard of the iPhone covers neither the field nor Salvar ${name}`, async ({ page }) => {
    await page.addInitScript(() => {
      const visible = Object.assign(new EventTarget(), { height: window.innerHeight, offsetTop: 0, scale: 1 });
      Object.defineProperty(window, "visualViewport", { value: visible, configurable: true });
    });
    const setArea = (values: { height: number; offsetTop: number }) =>
      page.evaluate((next) => {
        Object.assign(window.visualViewport!, next).dispatchEvent(new Event("resize"));
      }, values);
    const sheet = await openSheet(page, size.width);
    await page.setViewportSize(size);
    await setArea({ height: size.height, offsetTop: 0 });
    // At the middle of each edge, because the corners are round.
    const isSeen = (locator: Locator) =>
      locator.evaluate((element, { height, offsetTop }) => {
        const { left, top, bottom, width } = element.getBoundingClientRect();
        const isOnTop = [top + 1, bottom - 1].every((y) => element.contains(document.elementFromPoint(left + width / 2, y)));
        return isOnTop && top >= offsetTop && bottom <= offsetTop + height;
      }, area);

    const last = sheet.getByLabel("Horário (opcional)");
    await last.click();
    await setArea(area);
    await expect(last).toBeFocused();
    await expect.poll(() => isSeen(last)).toBe(true);
    const save = sheet.getByRole("button", { name: "Salvar" });
    await last.evaluate((element) => {
      const body = element.closest("form")!.parentElement!;
      body.scrollTop = body.scrollHeight;
    });
    await expect.poll(() => isSeen(save)).toBe(true);
    await save.click();
    await sheet.getByLabel("WhatsApp").focus();
    await expect.poll(() => isSeen(sheet.getByLabel("WhatsApp"))).toBe(true);

    await setArea({ height: size.height, offsetTop: 0 });
    await expect.poll(() => sheet.evaluate((element) => element.getBoundingClientRect().bottom)).toBe(size.height);
    expect(await sheet.evaluate(({ style }) => style.maxHeight + style.height + style.top + style.bottom)).toBe("");
  });
}
