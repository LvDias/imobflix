import type { BrowserContext, Page, Route } from "@playwright/test";
import { brandName } from "../lib/brand";
import { expectAccessible } from "./axe";
import { test } from "./https-site";
import { expect, owner } from "./test";

const password = "senhalonga1!";

const refuse = (route: Route, status: number, code = "error", field: string | null = null) =>
  route.fulfill({ status, json: { error: { code, field, message: "Erro" } } });

async function mockAccess(context: BrowserContext, { recoveryCodesLeft = null as number | null } = {}) {
  const api = { signedIn: false, resets: [] as unknown[] };
  await context.route("**/api/me", (route) =>
    api.signedIn ? route.fulfill({ json: { data: owner } }) : refuse(route, 401),
  );
  await context.route("**/api/sessions/refresh", (route) => refuse(route, 401));
  await context.route("**/api/password-recoveries", (route) => route.fulfill({ status: 204 }));
  await context.route("**/api/password-resets", (route) => {
    const body = route.request().postDataJSON();
    api.resets.push(body);
    return body.token === "valido" ? route.fulfill({ status: 204 }) : refuse(route, 404);
  });
  await context.route("**/api/sign-in", async (route) => {
    await openSecondStep(context);
    await route.fulfill({ json: { data: { status: "second_step_required" } } });
  });
  await context.route("**/api/sign-in/second-step", (route) => {
    const { code } = route.request().postDataJSON();
    if (code === "000000") return refuse(route, 422, "code_invalid", "code");
    if (code === "999999") return refuse(route, 401);
    api.signedIn = true;
    return route.fulfill({ json: { data: { recovery_codes_left: recoveryCodesLeft } } });
  });
  return api;
}

const openSecondStep = (context: BrowserContext) =>
  context.addCookies([
    { name: "__Host-second_step", value: "x", domain: "localhost", path: "/", secure: true, httpOnly: true, sameSite: "Lax" },
  ]);

const heading = (page: Page, name: string) => page.getByRole("heading", { level: 1, name });

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`recovery and second step have no axe violations at ${width}px ${colorScheme}`, async ({ page, context }) => {
      await mockAccess(context);
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });

      await page.goto("/recuperar-senha");
      await expect(page).toHaveTitle(`Recuperar senha · ${brandName}`);
      await page.getByRole("button", { name: "Enviar link" }).click();
      await expect(page.getByText("Informe um e-mail válido, como nome@exemplo.com.")).toBeVisible();
      await expectAccessible(page, width);
      await page.getByLabel("E-mail").fill(`${"a".repeat(60)}@exemplo.com`);
      await page.keyboard.press("Enter");
      await expect(heading(page, "Confira seu e-mail")).toBeFocused();
      await page.getByRole("button", { name: "Enviar de novo" }).click();
      await expect(page.getByText("Pedido enviado.")).toBeVisible();
      await expectAccessible(page, width);

      await page.goto("/redefinir-senha#token=vencido");
      await page.getByLabel("Nova senha").fill("curta");
      await page.keyboard.press("Enter");
      await expect(page.getByText("Use pelo menos 10 caracteres.")).toBeVisible();
      await expectAccessible(page, width);
      await page.getByLabel("Nova senha").fill(password);
      await page.keyboard.press("Enter");
      await expect(heading(page, "Este link não vale mais")).toBeFocused();
      await expectAccessible(page, width);

      await openSecondStep(context);
      await page.goto("/entrar/verificacao");
      await expect(page).toHaveTitle(`Verificação em duas etapas · ${brandName}`);
      await page.getByRole("textbox", { name: "Código do aplicativo" }).fill("000000");
      await page.keyboard.press("Enter");
      await expect(page.getByText(/^Código incorreto\./)).toBeVisible();
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Usar um código de recuperação" }).click();
      await expect(page.getByRole("textbox", { name: "Código de recuperação" })).toBeFocused();
      await expectAccessible(page, width);
    });
  }
}

test("the reset link leaves the address and history, is sent only on save and ends on the sign-in", async ({
  page,
  context,
}) => {
  const api = await mockAccess(context);
  const urls: string[] = [];
  context.on("request", (request) => urls.push(`${request.url()} ${request.headers().referer ?? ""}`));
  await page.goto("/redefinir-senha#token=valido");
  await expect(page).toHaveURL("/redefinir-senha");
  await expect(page.getByLabel("Nova senha")).toBeEnabled();
  expect(await page.evaluate(() => JSON.stringify([history.state, { ...localStorage }, { ...sessionStorage }]))).not.toContain("valido");
  expect(api.resets).toEqual([]);

  await page.getByLabel("Nova senha").fill(password);
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL("/entrar?aviso=senha-alterada");
  await expect(page.getByText("Senha alterada. Entre com a nova senha.")).toBeVisible();
  expect(api.resets).toEqual([{ token: "valido", password }]);
  expect(urls.join()).not.toContain("valido");
});

test("a missing token says that the link is not valid and leads to a new request", async ({ page, context }) => {
  await mockAccess(context);
  await page.goto("/redefinir-senha");
  await expect(heading(page, "Este link não vale mais")).toBeVisible();
  await page.getByRole("link", { name: "Pedir novo link" }).click();
  await expect(heading(page, "Recuperar senha")).toBeFocused();
  await expect(page).toHaveTitle(`Recuperar senha · ${brandName}`);
});

test("leaving the reset page forgets the token and the typed password", async ({ page, context }) => {
  await mockAccess(context);
  await page.goto("/redefinir-senha#token=valido");
  await page.getByLabel("Nova senha").fill(password);
  await page.getByRole("link", { name: brandName }).click();
  await expect(heading(page, "Entrar")).toBeVisible();
  await page.goBack();
  await expect(heading(page, "Este link não vale mais")).toBeVisible();
  await expect(page.getByLabel("Nova senha")).toHaveCount(0);
});

test("the password leads to the second step, and a recovery code to the wanted page with a notice", async ({
  page,
  context,
}) => {
  await mockAccess(context, { recoveryCodesLeft: 9 });
  await page.goto("/clientes");
  await expect(page).toHaveURL("/entrar?voltar=%2Fclientes");
  await page.getByLabel("E-mail").fill(owner.email);
  await page.getByLabel("Senha", { exact: true }).fill(password);
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL("/entrar/verificacao?voltar=%2Fclientes");
  await page.getByRole("button", { name: "Usar um código de recuperação" }).click();
  await page.getByRole("textbox", { name: "Código de recuperação" }).fill("a1b2-c3d4-e5f6");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL("/clientes");
  await expect(heading(page, "Clientes")).toBeVisible();
  await expect(page.getByText("Você usou um código de recuperação. Restam 9.")).toBeVisible();
});

test("the warning about the last recovery code stays until the person closes it", async ({ page, context }) => {
  await mockAccess(context, { recoveryCodesLeft: 0 });
  await page.setViewportSize({ width: 360, height: 800 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/entrar?voltar=%2Fclientes");
  await page.getByLabel("E-mail").fill(owner.email);
  await page.getByLabel("Senha", { exact: true }).fill(password);
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: "Usar um código de recuperação" }).click();
  await page.getByRole("textbox", { name: "Código de recuperação" }).fill("a1b2-c3d4-e5f6");
  await page.keyboard.press("Enter");
  const warning = page.getByText(/^Você usou seu último código de recuperação\./);
  await expect(warning).toBeVisible();
  await page.waitForTimeout(6_000);
  await expect(warning).toBeVisible();
  await expectAccessible(page, 360);
  const close = page.getByRole("button", { name: "Fechar" });
  expect((await close.boundingBox())?.height).toBe(44);
  await close.click();
  await expect(warning).toHaveCount(0);
});

test("an invitation survives the sign-in with a second step", async ({ page, context }) => {
  await mockAccess(context);
  await context.route("**/api/opened-invitation", (route) =>
    route.fulfill({ json: { data: { kind: "member", workspace_name: "Imóveis Exemplo", workspace_kind: "individual", role: "assistant", viewer: "recipient" } } }),
  );
  await page.goto("/entrar?voltar=/convite");
  await page.getByLabel("E-mail").fill(owner.email);
  await page.getByLabel("Senha", { exact: true }).fill(password);
  await page.keyboard.press("Enter");
  await page.getByRole("textbox", { name: "Código do aplicativo" }).fill("123456");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL("/convite");
  await expect(heading(page, "Convite para Imóveis Exemplo")).toBeVisible();
});

test("without a pending password step, or once it ends, the second step goes back to the sign-in", async ({
  page,
  context,
}) => {
  await mockAccess(context);
  await page.goto("/entrar/verificacao?voltar=/clientes");
  await expect(page).toHaveURL("/entrar?aviso=entre-de-novo&voltar=%2Fclientes");
  await expect(page.getByText("Entre de novo para continuar.")).toBeVisible();

  await page.goto("/entrar/verificacao?voltar=//evil.example");
  await expect(page).toHaveURL("/entrar?aviso=entre-de-novo");

  await openSecondStep(context);
  await page.goto("/entrar/verificacao?voltar=/clientes");
  await page.getByRole("textbox", { name: "Código do aplicativo" }).fill("999999");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL("/entrar?aviso=entre-de-novo&voltar=%2Fclientes");
});

for (const [width, colorScheme] of [[320, "dark"], [1280, "light"]] as const) {
  test(`a sign-in told to wait leads to the recovery, which leads to the last link, at ${width}px`, async ({ page, context }) => {
    await mockAccess(context);
    for (const path of ["sign-in", "password-recoveries"]) {
      await context.route(`**/api/${path}`, (route) => refuse(route, 429, "rate_limited"));
    }
    await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.goto("/entrar");
    await page.getByRole("textbox", { name: "E-mail" }).fill("ana@exemplo.com");
    await page.getByLabel("Senha", { exact: true }).fill(password);
    await page.keyboard.press("Enter");
    const alert = page.getByRole("alert").filter({ hasText: "Muitas tentativas." });
    await expect(alert).toBeVisible();
    await expectAccessible(page, width);
    await alert.getByRole("link", { name: "Esqueci minha senha" }).click();

    await expect(heading(page, "Recuperar senha")).toBeVisible();
    await page.getByRole("textbox", { name: "E-mail" }).fill("ana@exemplo.com");
    await page.keyboard.press("Enter");
    await expect(alert).toContainText("abra o mais recente");
    await expectAccessible(page, width);
  });
}
