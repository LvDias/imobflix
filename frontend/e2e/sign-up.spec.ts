import type { Page, Route } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { legalVersions } from "../lib/legal";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";

type SignUp = components["schemas"]["SignUpDto"];
type ChannelStatus = components["schemas"]["ChannelStatusDto"];

const sent = (address: string, waitSeconds = 60): ChannelStatus => ({
  state: "code_sent",
  address,
  code_expires_at: new Date(Date.now() + 600_000).toISOString(),
  resend_available_at: waitSeconds ? new Date(Date.now() + waitSeconds * 1000).toISOString() : null,
  resend_block: null,
});
const refuse = (route: Route, status: number, code = "error", field: string | null = null, message = "Erro") =>
  route.fulfill({
    status,
    headers: status === 429 ? { "Retry-After": "60" } : {},
    json: { error: { code, field, message } },
  });

async function mockApi(page: Page, { waitSeconds = 60, invitation = 404, open = true } = {}) {
  const api = {
    current: undefined as SignUp | undefined,
    signedIn: false,
    phoneInUse: false,
    terms: legalVersions[legalVersions.length - 1].number as string | undefined,
    signUps: [] as components["schemas"]["CreateSignUpBody"][],
  };
  const answer = (route: Route, status = 200) => route.fulfill({ status, json: { data: api.current } });
  await page.route("**/api/me", (route) =>
    api.signedIn
      ? route.fulfill({ json: { data: { ...owner, workspace: null, workspaces: [] } } })
      : refuse(route, 401),
  );
  await page.route("**/api/sessions/refresh", (route) => refuse(route, 401));
  await page.route("**/api/terms", (route) =>
    api.terms ? route.fulfill({ json: { data: { version: api.terms } } }) : refuse(route, 404),
  );
  await page.route("**/api/opened-invitation", (route) => route.fulfill({ status: invitation, json: invitation === 200 ? { data: { kind: "member" } } : {} }));
  await page.route("**/api/sign-ups", (route) => {
    if (route.request().method() === "GET") return route.fulfill({ json: { data: { open } } });
    const body = route.request().postDataJSON();
    api.signUps.push(body);
    api.current = {
      email: sent(body.email, waitSeconds),
      phone: sent(`+55${body.phone.replace(/\D/g, "")}`, waitSeconds),
      completed: false,
    };
    return answer(route, 201);
  });
  await page.route("**/api/sign-ups/current", (route) =>
    api.current && !api.current.completed ? answer(route) : refuse(route, 401),
  );
  await page.route("**/api/sign-ups/current/phone", (route) => {
    if (!api.current) return refuse(route, 401);
    api.phoneInUse = false;
    api.current.phone = sent(`+55${route.request().postDataJSON().phone.replace(/\D/g, "")}`);
    return answer(route);
  });
  await page.route("**/api/sign-ups/current/*/confirm", (route) => {
    if (!api.current) return refuse(route, 401);
    const channel = route.request().url().includes("/email/") ? "email" : "phone";
    if (route.request().postDataJSON().code !== "123456") {
      return refuse(route, 422, "code_invalid", "code", "Código incorreto. Confira e tente de novo.");
    }
    if (channel === "phone" && api.phoneInUse) {
      api.current.phone = { ...api.current.phone, state: "in_use", resend_available_at: null };
      return refuse(route, 422, "validation_error", "phone", "Este celular já está em uso em outro cadastro.");
    }
    api.current[channel] = { ...api.current[channel], state: "confirmed", resend_available_at: null };
    api.current.completed = api.current.email.state === "confirmed" && api.current.phone.state === "confirmed";
    api.signedIn = api.current.completed;
    return answer(route);
  });
  return api;
}

async function fillSignUp(page: Page, email = "ana@exemplo.com") {
  await page.getByLabel("Nome completo").fill("Ana Exemplo");
  await page.getByRole("textbox", { name: "E-mail", exact: true }).fill(email);
  await page.getByLabel("Celular com DDD").fill("11912345678");
  await page.getByLabel("Senha", { exact: true }).fill("senhalonga1!");
  await page.getByRole("checkbox", { name: /^Li e aceito/ }).check();
}
const submit = (page: Page) => page.getByRole("button", { name: "Continuar", exact: true }).click();

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`a closed sign-up has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await mockApi(page, { open: false });
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto("/cadastro");
      await expect(page.getByRole("heading", { level: 1, name: "O cadastro está fechado no momento" })).toBeVisible();
      await expect(page.getByLabel("Nome completo")).toHaveCount(0);
      await expectAccessible(page, width);
      await page.getByRole("link", { name: "Entrar", exact: true }).click();
      await expect(page).toHaveURL(/\/entrar$/);

      await mockApi(page, { open: false, invitation: 200 });
      await page.goto("/cadastro");
      await expect(page.getByLabel("E-mail", { exact: true })).toHaveAccessibleDescription(
        "Use o e-mail que recebeu o convite.",
      );
      await expectAccessible(page, width);

      const closed = "O cadastro está fechado no momento. Se você recebeu um convite, abra o link do e-mail neste navegador.";
      await page.route("**/api/sign-ups", (route) => refuse(route, 403, "sign_up_closed", null, closed));
      await fillSignUp(page);
      await submit(page);
      await expect(page.getByRole("alert").filter({ hasText: closed })).toBeVisible();
      await expect(page.getByLabel("Nome completo")).toHaveValue("Ana Exemplo");
      await expectAccessible(page, width);
    });

    test(`sign-up and verification have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      const api = await mockApi(page);
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto("/cadastro/verificacao");
      await expect(page.getByRole("heading", { level: 1, name: "Nenhum cadastro em andamento" })).toBeVisible();
      await expectAccessible(page, width);

      await page.getByRole("link", { name: "Fazer cadastro" }).click();
      await expect(page.getByRole("heading", { level: 1, name: "Fazer cadastro" })).toBeFocused();
      await expectAccessible(page, width);
      await submit(page);
      await expect(page.getByLabel("Nome completo")).toBeFocused();
      await expectAccessible(page, width);

      await fillSignUp(page, `${"endereco.muito.longo.".repeat(3)}ana@exemplo.com`);
      await submit(page);
      await expect(page.getByRole("heading", { level: 1, name: "Confirme seu e-mail e seu celular" })).toBeFocused();
      await expect(page.getByText(/^Reenviar em 0:/)).toHaveCount(2);
      await expectAccessible(page, width);

      await page.getByLabel("Código do e-mail").fill("000000");
      await page.keyboard.press("Enter");
      await expect(page.getByText("Código incorreto. Confira e tente de novo.")).toBeVisible();
      api.phoneInUse = true;
      await page.getByLabel("Código do celular").fill("123456");
      await page.keyboard.press("Enter");
      await expect(page.getByText("Este celular já está em uso em outro cadastro.")).toBeVisible();
      await expectAccessible(page, width);

      await page.getByRole("button", { name: "Usar outro número" }).click();
      await expect(page.getByLabel("Novo celular com DDD")).toBeFocused();
      await expectAccessible(page, width);
      await page.keyboard.type("21987654321");
      await page.keyboard.press("Enter");
      await expect(page.getByLabel("Código do celular")).toBeFocused();
      await page.keyboard.type("123456");
      await page.keyboard.press("Enter");
      await expect(page.getByText("Celular confirmado")).toBeVisible();
      await expect(page.getByLabel("Código do e-mail")).toBeFocused();
      await expectAccessible(page, width);
    });
  }
}

for (const width of [360, 1280]) {
  test(`a sign-up waits for terms this page can show, at ${width}px`, async ({ page }) => {
    const api = await mockApi(page);
    api.terms = undefined;
    await page.setViewportSize({ width, height: 800 });
    await page.goto("/cadastro");
    await fillSignUp(page);
    await submit(page);
    const retry = page.getByRole("button", { name: "Tentar novamente" });
    await expect(retry).toBeVisible();
    await expectAccessible(page, width);

    api.terms = "9.9";
    await retry.click();
    await expect(page.getByText(/^Os termos mudaram\..* Você vai precisar preencher de novo\.$/)).toBeVisible();
    await submit(page);
    await expectAccessible(page, width);
    await expect(page.getByLabel("Senha", { exact: true })).toHaveValue("senhalonga1!");
    expect(api.signUps).toEqual([]);

    api.terms = legalVersions[legalVersions.length - 1].number;
    await page.reload();
    await fillSignUp(page);
    await submit(page);
    await expect(page.getByRole("heading", { level: 1, name: "Confirme seu e-mail e seu celular" })).toBeVisible();
    expect(api.signUps).toMatchObject([{ terms_version: legalVersions[legalVersions.length - 1].number }]);
  });
}

test("main buttons and checkbox rows are 44px tall at 360px and the secondary ones stack", async ({ page }) => {
  await mockApi(page);
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto("/cadastro");
  await fillSignUp(page);
  for (const label of [/^Li e aceito/, /^Quero receber/]) {
    expect((await page.locator("label", { hasText: label }).boundingBox())?.height).toBeGreaterThanOrEqual(44);
  }
  expect(await page.getByRole("button", { name: "Continuar", exact: true }).boundingBox()).toMatchObject({ height: 44, width: 328 });
  await submit(page);
  const phone = page.getByRole("region", { name: "Celular" });
  await expect(phone.getByRole("status")).toHaveCount(2);
  const resend = await phone.getByRole("button", { name: /Reenviar/ }).boundingBox();
  const other = await phone.getByRole("button", { name: "Usar outro número" }).boundingBox();
  expect(resend).toMatchObject({ height: 44, width: 328 });
  expect(other).toMatchObject({ height: 44, width: 328 });
  expect(other?.y).toBeGreaterThan(resend?.y ?? 0);
});

test("the keyboard goes through the sign-up form in order", async ({ page }) => {
  await mockApi(page);
  await page.goto("/cadastro");
  await expect(page.getByLabel("Nome completo")).toBeEnabled();
  await page.getByLabel("Nome completo").focus();
  for (const target of [
    page.getByLabel("E-mail"),
    page.getByLabel("Celular com DDD"),
    page.getByLabel("Senha", { exact: true }),
    page.getByRole("button", { name: "Mostrar senha" }),
    page.getByRole("checkbox", { name: /^Li e aceito/ }),
    page.getByRole("link", { name: "Termos de uso (abre em nova aba)" }),
    page.getByRole("link", { name: "Política de privacidade (abre em nova aba)" }),
    page.getByRole("checkbox", { name: /^Quero receber/ }),
    page.getByRole("button", { name: "Continuar", exact: true }),
    page.getByRole("main").getByRole("link", { name: "Entrar" }),
  ]) {
    await page.keyboard.press("Tab");
    await expect(target).toBeFocused();
  }
});

test("Corrigir meus dados brings back name, e-mail and phone, and never the password", async ({ page }) => {
  const api = await mockApi(page);
  await page.goto("/cadastro");
  await fillSignUp(page);
  await submit(page);
  await page.getByLabel("Código do e-mail").fill("11");
  for (const input of await page.locator("input[name=password]").all()) await expect(input).toHaveValue("");
  await page.getByRole("link", { name: "Corrigir meus dados" }).click();
  await expect(page.getByLabel("Nome completo")).toHaveValue("Ana Exemplo");
  await expect(page.getByRole("textbox", { name: "E-mail", exact: true })).toHaveValue("ana@exemplo.com");
  await expect(page.getByLabel("Celular com DDD")).toHaveValue("(11) 91234-5678");
  await expect(page.getByLabel("Senha", { exact: true })).toHaveValue("");
  await expect(page.getByRole("checkbox", { name: /^Li e aceito/ })).not.toBeChecked();

  await fillSignUp(page, "ana.nova@exemplo.com");
  await submit(page);
  await expect(page.getByText("Código enviado para ana.nova@exemplo.com.")).toBeVisible();
  await expect(page.getByLabel("Código do e-mail")).toHaveValue("");
  expect(api.signUps).toHaveLength(2);

  await page.goBack();
  await expect(page.getByLabel("Senha", { exact: true })).toHaveValue("");
});

test("channel states and countdowns survive a reload", async ({ page }) => {
  await mockApi(page);
  await page.goto("/cadastro");
  await fillSignUp(page);
  await submit(page);
  await page.getByLabel("Código do e-mail").fill("123456");
  await page.keyboard.press("Enter");
  await expect(page.getByText("E-mail confirmado")).toBeVisible();
  await page.reload();
  await expect(page.getByText("E-mail confirmado")).toBeVisible();
  await expect(page.getByText(/^Reenviar em 0:[1-5]\d$/)).toBeVisible();
  await expect(page.getByLabel("Código do celular")).toHaveValue("");
});

for (const [invitation, path] of [
  [404, "/criar-conta"],
  [200, "/convite"],
] as const) {
  test(`both codes lead to ${path}, leaving nothing in browser storage`, async ({ page }) => {
    await mockApi(page, { invitation });
    await page.goto("/cadastro");
    await fillSignUp(page);
    await submit(page);
    await page.getByLabel("Código do e-mail").fill("123456");
    await page.keyboard.press("Enter");
    await expect(page.getByLabel("Código do celular")).toBeFocused();
    await page.keyboard.type("123456");
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(new RegExp(`${path}$`));
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    const stored = await page.evaluate(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }]));
    expect(stored).not.toMatch(/ana|91234|senha|123456/i);
  });
}
