import AxeBuilder from "@axe-core/playwright";
import type { BrowserContext, Page, Route } from "@playwright/test";
import { brandName } from "../lib/brand";
import type { components } from "../lib/api/schema";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];

const secret = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";
const recoveryCodes = Array.from({ length: 10 }, (_, index) => `a1b2-c3d4-e5f${index}`);

const session = (index: number, changes: Partial<Schemas["SessionDto"]> = {}): Schemas["SessionDto"] => ({
  id: `0193e0a0-0000-7000-8000-${String(index).padStart(12, "0")}`,
  device: "Safari no iPhone",
  mobile: true,
  current: false,
  last_used_at: "2026-01-05T15:00:00Z",
  ...changes,
});

const refuse = (route: Route, status: number, code = "error", field: string | null = null, message = "Erro") =>
  route.fulfill({ status, json: { error: { code, field, message } } });

async function mockSecurity(context: BrowserContext) {
  const api = {
    twoFactor: { enabled: false, recovery_codes_left: 0 },
    sessions: [session(1, { device: "Chrome no Windows", mobile: false, current: true }), session(2), session(3, { device: null })],
    total: 0,
  };
  await context.route("**/api/sessions?**", (route) =>
    route.fulfill({
      json: { data: api.sessions, meta: { page: 1, per_page: 20, total: api.total || api.sessions.length } },
    }),
  );
  await context.route("**/api/sessions", (route) => route.fulfill({ status: 204 }));
  await context.route("**/api/two-factor", (route) =>
    route.request().method() === "GET"
      ? route.fulfill({ json: { data: api.twoFactor } })
      : route.fulfill({
          json: {
            data: { secret, otpauth_uri: `otpauth://totp/Imobflix:ana%40exemplo.com?secret=${secret}&issuer=Imobflix` },
          },
        }),
  );
  await context.route("**/api/two-factor/confirm", (route) => {
    if (route.request().postDataJSON().code !== "123456") return refuse(route, 422, "code_invalid", "code");
    api.twoFactor = { enabled: true, recovery_codes_left: 10 };
    return route.fulfill({ json: { data: { recovery_codes: recoveryCodes } } });
  });
  await context.route("**/api/marketing-consent", (route) => {
    const body = route.request().postDataJSON();
    return route.fulfill({
      json: { data: body ? { ...body, granted_at: "2026-12-22T15:00:00Z" } : { granted: false } },
    });
  });
  await context.route("**/api/contact-changes/*", (route) => refuse(route, 502, "external_service_error"));
  return api;
}

async function expectAccessible(page: Page, width: number) {
  const dark = await page.evaluate(() => window.matchMedia("(prefers-color-scheme: dark)").matches);
  await expect(page.locator("html")).toHaveClass(dark ? /dark/ : /light/);
  await page.waitForFunction(() => document.getAnimations().length === 0);
  const results = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
    .analyze();
  expect(results.violations).toEqual([]);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
}

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const heading = (page: Page, name: string | RegExp) => page.getByRole("heading", { name });

async function openPage(page: Page, width = 360, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto("/configuracoes/seguranca");
  await expect(page.getByText("Em uso agora")).toBeVisible();
}

async function toCodes(page: Page) {
  await button(page, "Ativar").click();
  await page.getByLabel("Senha atual").fill("senha");
  await page.keyboard.press("Enter");
  await expect(heading(page, /^Etapa 2/)).toBeFocused();
  await button(page, "Continuar").click();
  await expect(heading(page, /^Etapa 3/)).toBeFocused();
  await page.getByLabel("Código do aplicativo").fill("123 456");
  await page.keyboard.press("Enter");
  await expect(heading(page, /^Etapa 4/)).toBeFocused();
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the page and its forms have no axe violations at ${width}px ${colorScheme}`, async ({ page, context }) => {
      const api = await mockSecurity(context);
      api.total = 45;
      api.twoFactor = { enabled: true, recovery_codes_left: 2 };
      await openPage(page, width, colorScheme);
      await expect(page).toHaveTitle(`Segurança · ${brandName}`);
      await expect(page.getByText("Página 1 de 3 · 45 registros")).toBeVisible();
      await expect(page.getByText(/^Restam poucos códigos/)).toBeVisible();
      const consent = page.getByRole("checkbox", { name: "Quero receber novidades e ofertas do Imobflix" });
      await consent.focus();
      await page.keyboard.press("Space");
      await expect(page.getByText(/^Autorizado em 22\/12\/2026\./)).toBeVisible();
      await expect(consent).toBeFocused();
      await expectAccessible(page, width);

      await button(page, "Alterar senha").click();
      await button(page, "Alterar senha").click();
      await expect(page.getByText("Preencha este campo.")).toHaveCount(2);
      await expectAccessible(page, width);

      await button(page, "Alterar celular").click();
      await page.getByLabel("Novo celular com DDD").fill("11988887777");
      await page.getByLabel("Senha atual").fill("senha");
      await page.keyboard.press("Enter");
      await expect(page.getByLabel("Código do celular")).toBeFocused();
      await expect(page.locator("form").getByRole("status")).toHaveCount(2);
      await expect(page.getByText(/^Não conseguimos enviar pelo WhatsApp/)).toBeVisible();
      await expectAccessible(page, width);

      await button(page, "Desativar").click();
      await button(page, "Usar um código de recuperação").click();
      await expectAccessible(page, width);

      await button(page, "Encerrar todas as sessões").click();
      await expect(button(page, "Cancelar").last()).toBeFocused();
      await expectAccessible(page, width);
    });

    test(`turning two-step verification on has no axe violations at ${width}px ${colorScheme}`, async ({
      page,
      context,
    }) => {
      await mockSecurity(context);
      await openPage(page, width, colorScheme);
      await button(page, "Ativar").click();
      await page.getByLabel("Senha atual").fill("senha");
      await page.keyboard.press("Enter");
      const qr = page.getByRole("img", { name: "QR code para o aplicativo autenticador" });
      await expect(heading(page, /^Etapa 2/)).toBeFocused();
      if (width === 360) {
        await expect(qr).toBeHidden();
        await expect(page.getByRole("link", { name: "Abrir no aplicativo" })).toBeVisible();
        await button(page, "Mostrar QR code").click();
      } else {
        await expect(page.getByRole("link", { name: "Abrir no aplicativo" })).toBeHidden();
      }
      expect(await qr.boundingBox()).toMatchObject({ width: 200, height: 200 });
      expect(await qr.locator("path").first().evaluate((path) => getComputedStyle(path).fill)).toBe("rgb(255, 255, 255)");
      await expectAccessible(page, width);
      await button(page, "Continuar").click();
      await page.getByLabel("Código do aplicativo").fill("111111");
      await page.keyboard.press("Enter");
      await expect(page.getByText(/^Código incorreto\. Confira também/)).toBeVisible();
      await expectAccessible(page, width);
      await page.getByLabel("Código do aplicativo").fill("123456");
      await page.keyboard.press("Enter");
      await button(page, "Concluir").click();
      await expect(page.getByText("Confirme que você guardou os códigos.")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`loading and error states have no axe violations at ${width}px ${colorScheme}`, async ({ page, context }) => {
      await mockSecurity(context);
      await openPage(page, width, colorScheme);
      await context.route("**/api/two-factor", () => {});
      await context.route("**/api/sessions?**", (route) => refuse(route, 422));
      await page.reload();
      await expect(page.getByText("Não foi possível carregar suas sessões.")).toBeVisible();
      await expect(page.getByText("Carregando verificação em duas etapas…")).toBeAttached();
      await expectAccessible(page, width);
    });
  }
}

test("the key and the codes never leave the page nor reach the browser storage", async ({ page, context }) => {
  await mockSecurity(context);
  const seen: string[] = [];
  page.on("request", (request) => seen.push(request.url() + (request.postData() ?? "")));
  page.on("console", (message) => seen.push(message.text()));
  await openPage(page);
  await toCodes(page);
  const stored = await page.evaluate(() =>
    JSON.stringify([{ ...localStorage }, { ...sessionStorage }, document.cookie, history.state, location.href]),
  );
  for (const text of [...seen, stored]) {
    expect(text).not.toContain(secret);
    expect(text).not.toContain(recoveryCodes[0]);
  }
  expect(seen.filter((entry) => /^https?:/.test(entry) && new URL(entry.split(/[{\s]/)[0]).hostname !== "localhost")).toEqual([]);
});

test("the recovery codes can be saved to a file, and leaving before confirming asks first", async ({ page, context }) => {
  await mockSecurity(context);
  await openPage(page, 1280);
  await toCodes(page);
  const downloading = page.waitForEvent("download");
  await button(page, "Baixar").click();
  const file = await downloading;
  expect(file.suggestedFilename()).toBe("imobflix-codigos-de-recuperacao.txt");
  const chunks: Buffer[] = [];
  for await (const chunk of await file.createReadStream()) chunks.push(Buffer.from(chunk));
  expect(Buffer.concat(chunks).toString()).toBe(recoveryCodes.join("\n"));

  const questions: string[] = [];
  page.on("dialog", (dialog) => {
    questions.push(dialog.type());
    void dialog.dismiss();
  });
  await page.getByRole("link", { name: "Clientes", exact: true }).filter({ visible: true }).click();
  await expect.poll(() => questions).toEqual(["beforeunload"]);
  await expect(page.getByText(recoveryCodes[0])).toBeVisible();

  await page.getByRole("checkbox", { name: /^Guardei os códigos/ }).check();
  await button(page, "Concluir").click();
  await expect(heading(page, "Verificação em duas etapas")).toBeFocused();
  await expect(page.getByText(recoveryCodes[0])).toHaveCount(0);
  await page.getByRole("link", { name: "Clientes", exact: true }).filter({ visible: true }).click();
  await expect(page).toHaveURL("/clientes");
  expect(questions).toHaveLength(1);
});

test("leaving the page in the middle forgets the password and the key", async ({ page, context }) => {
  await mockSecurity(context);
  await openPage(page, 1280);
  await button(page, "Ativar").click();
  await page.getByLabel("Senha atual").fill("senha");
  await page.keyboard.press("Enter");
  await expect(heading(page, /^Etapa 2/)).toBeVisible();
  await page.getByRole("link", { name: "Clientes", exact: true }).filter({ visible: true }).click();
  await expect(page).toHaveURL("/clientes");
  expect(await page.content()).not.toContain(secret);
  await page.goBack();
  await expect(button(page, "Ativar")).toBeVisible();
  await expect(heading(page, /^Etapa/)).toHaveCount(0);
});

test("ending all sessions leads to the sign-in page with the notice", async ({ page, context }) => {
  await mockSecurity(context);
  await openPage(page);
  await context.route("**/api/me", (route) => refuse(route, 401));
  await context.route("**/api/sessions/refresh", (route) => refuse(route, 401));
  await context.route("**/api/me", (route) => route.fulfill({ json: { data: owner } }), { times: 1 });
  await button(page, "Encerrar todas as sessões").click();
  await button(page, "Encerrar todas").click();
  await expect(page).toHaveURL("/entrar?aviso=sessoes-encerradas");
  await expect(page.getByText("Todas as sessões foram encerradas.")).toBeVisible();
});

test("buttons are 44px tall and full width at 360px", async ({ page, context }) => {
  await mockSecurity(context);
  await openPage(page);
  for (const name of ["Alterar e-mail", "Alterar senha", "Ativar", "Sair", "Encerrar todas as sessões"]) {
    expect(await button(page, name).boundingBox()).toMatchObject({ height: 44, width: 294 });
  }
  await button(page, "Alterar senha").click();
  expect(await button(page, "Cancelar").boundingBox()).toMatchObject({ height: 44, width: 294 });
});
