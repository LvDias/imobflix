import type { Page } from "@playwright/test";
import { savedProfile } from "../features/profile/components/test-support";
import { legalVersions } from "../lib/legal";
import { expect, test } from "./test";

const failed = { status: 500, json: { error: { code: "internal", field: null, message: "Erro" } } };

async function sendFromTheEnd(page: Page, name: RegExp) {
  const submit = page.getByRole("button", { name });
  await expect(submit).toBeEnabled();
  await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
  expect(await page.evaluate(() => window.scrollY)).toBeGreaterThan(0);
  await submit.click();
  const notice = page.getByRole("alert").filter({ hasText: /^Não (foi possível concluir|deu para confirmar)/ });
  await expect(notice).toBeVisible();
  await expect(notice).toBeInViewport({ ratio: 1 });
}

for (const width of [360, 1280]) {
  test.describe(`${width}px`, () => {
    test.beforeEach(({ page }) => page.setViewportSize({ width, height: 640 }));

    test("a sign-up that fails brings the notice into view", async ({ page }) => {
      await page.route("**/api/me", (route) => route.fulfill({ status: 401, json: {} }));
      await page.route("**/api/sessions/refresh", (route) => route.fulfill({ status: 401, json: {} }));
      await page.route("**/api/opened-invitation", (route) => route.fulfill({ status: 404, json: {} }));
      await page.route("**/api/terms", (route) => route.fulfill({ json: { data: { version: legalVersions[legalVersions.length - 1].number } } }));
      await page.route("**/api/sign-ups", (route) =>
        route.fulfill(route.request().method() === "GET" ? { json: { data: { open: true } } } : failed),
      );
      await page.goto("/cadastro");
      await page.getByLabel("Nome completo").fill("Ana Exemplo");
      await page.getByRole("textbox", { name: "E-mail", exact: true }).fill("ana@exemplo.com");
      await page.getByLabel("Celular com DDD").fill("11912345678");
      await page.getByLabel("Senha", { exact: true }).fill("senhalonga1!");
      await page.getByRole("checkbox", { name: /^Li e aceito/ }).check();
      await sendFromTheEnd(page, /^Continuar$/);
    });

    for (const step of ["identificacao", "contato", "atuacao", "apresentacao"]) {
      test(`the step ${step} of the profile that fails brings the notice into view`, async ({ page }) => {
        await page.route("**/api/profile", (route) => route.fulfill({ json: { data: savedProfile } }));
        await page.route(/\/api\/profile\/[a-z-]+$/, (route) => route.fulfill(failed));
        await page.goto(`/configuracoes/perfil?etapa=${step}`);
        await sendFromTheEnd(page, /^Salvar e/);
      });
    }
  });
}
