import type { BrowserContext, Page, Route } from "@playwright/test";
import { savedProfile } from "../features/profile/components/test-support";
import { brandName } from "../lib/brand";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";

const password = "senhalonga1!";

const bia = {
  ...owner,
  id: "0193e0a0-0000-7000-8000-000000000003",
  name: "Bia Exemplo",
  email: "bia@exemplo.com",
  workspace: { id: "0193e0a0-0000-7000-8000-000000000004", role: "assistant", permissions: ["member:read"] },
};

const unauthorized = (route: Route) =>
  route.fulfill({ status: 401, json: { error: { code: "unauthorized", message: "Entre", field: null } } });

async function fakeSession(context: BrowserContext, start: { access: boolean; refresh: boolean }) {
  const session = { ...start, refreshes: 0, refreshing: 0, mostAtOnce: 0, user: owner };
  await context.route("**/api/me", (route) =>
    session.access ? route.fulfill({ json: { data: session.user } }) : unauthorized(route),
  );
  await context.route("**/api/sessions/refresh", async (route) => {
    session.refreshes++;
    if (!session.refresh) return unauthorized(route);
    session.mostAtOnce = Math.max(session.mostAtOnce, ++session.refreshing);
    await new Promise((resolve) => setTimeout(resolve, 200));
    session.refreshing--;
    session.access = true;
    return route.fulfill({ status: 204 });
  });
  await context.route("**/api/sign-in", (route) => {
    if (route.request().postDataJSON().password !== password) return unauthorized(route);
    session.access = session.refresh = true;
    session.user = route.request().postDataJSON().email === bia.email ? bia : owner;
    return route.fulfill({ json: { data: { status: "signed_in" } } });
  });
  await context.route("**/api/sign-out", (route) => {
    session.access = session.refresh = false;
    return route.fulfill({ status: 204 });
  });
  return session;
}

const heading = (page: Page, name: string) => page.getByRole("heading", { level: 1, name });

async function comeBackUntilAt(page: Page, address: string) {
  await expect(async () => {
    // As in the browser: it starts at the document, where PersonWatch listens, and bubbles to the window.
    await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
    await expect(page).toHaveURL(address, { timeout: 1_000 });
  }).toPass({ timeout: 15_000 });
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`sign-in states have no axe violations at ${width}px ${colorScheme}`, async ({ page, context }) => {
      await fakeSession(context, { access: false, refresh: false });
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto("/entrar?aviso=sessao-encerrada");
      await expect(page).toHaveTitle(`Entrar · ${brandName}`);
      await expect(page.getByText("Sua sessão terminou. Entre de novo.")).toBeVisible();
      // The form is disabled, and paler, until the page can answer.
      await expect(page.getByRole("button", { name: "Entrar" })).toBeEnabled();
      await expectAccessible(page, width);

      await page.getByRole("button", { name: "Entrar" }).click();
      await expect(page.getByText("Preencha este campo.")).toHaveCount(2);
      await expectAccessible(page, width);

      await page.getByLabel("E-mail").fill("ana@exemplo.com");
      await page.getByLabel("Senha", { exact: true }).fill("errada");
      await page.keyboard.press("Enter");
      await expect(page.getByText("E-mail ou senha incorretos.")).toBeVisible();
      await expect(page.getByLabel("Senha", { exact: true })).toBeFocused();
      await expect(page.getByLabel("Senha", { exact: true })).toHaveValue("");
      await expectAccessible(page, width);
    });

    test(`the unreachable session state has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await page.route("**/api/me", (route) => route.fulfill({ status: 500, json: {} }));
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto("/clientes");
      await expect(page.getByRole("button", { name: "Tentar novamente" })).toBeVisible({ timeout: 15_000 });
      await expectAccessible(page, width);
    });
  }
}

test("signing in returns to the wanted page, and signing out leaves nothing behind", async ({ page, context }) => {
  await fakeSession(context, { access: false, refresh: false });
  await page.goto("/configuracoes?origem=teste");
  await expect(page).toHaveURL("/entrar?voltar=%2Fconfiguracoes%3Forigem%3Dteste");

  await page.getByLabel("E-mail").fill("ana@exemplo.com");
  await page.getByLabel("Senha", { exact: true }).fill(password);
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL("/configuracoes?origem=teste");
  await expect(page.getByText("Ana Exemplo")).toBeVisible();
  const stored = await page.evaluate(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }, document.cookie]));
  expect(stored).not.toContain("ana@exemplo.com");

  await page.getByRole("link", { name: "Clientes", exact: true }).filter({ visible: true }).click();
  await expect(heading(page, "Clientes")).toBeVisible();
  await page.getByRole("link", { name: "Configurações", exact: true }).filter({ visible: true }).click();
  await page.getByRole("button", { name: "Sair" }).click();
  await expect(page).toHaveURL("/entrar");
  await expect(heading(page, "Entrar")).toBeVisible();
  await expect(page.getByLabel("E-mail")).toHaveValue("");
  await expect(page.getByText("Ana Exemplo")).toHaveCount(0);

  await page.goBack();
  await expect(page.getByText("Ana Exemplo")).toHaveCount(0);
  await expect(page).toHaveURL("/entrar?voltar=%2Fclientes");
});

test("the form accepts typing only once it can keep and send it", async ({ page, context }) => {
  await fakeSession(context, { access: false, refresh: false });
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  await page.route("**/_next/static/**/*.js", async (route) => {
    await held;
    await route.continue();
  });
  await page.goto("/entrar", { waitUntil: "commit" });
  await expect(page.getByLabel("E-mail")).toBeDisabled();
  await expect(page.getByLabel("Senha", { exact: true })).toBeDisabled();
  await expect(page.getByRole("button", { name: "Entrar" })).toBeDisabled();
  release();
  await page.getByLabel("E-mail").fill("ana@exemplo.com");
  await page.getByLabel("Senha", { exact: true }).fill(password);
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL("/");
  await expect(heading(page, "Início")).toBeVisible();
});

// Criterion 23 of docs/product/phase-1.md: two tabs refreshing at the same time do not sign the user out. The server is
// simulated and gives no tokens: how the real one takes a replaced token is of the tests of `crates/auth`.
test("tabs opened together after the access expired refresh one at a time and stay signed in", async ({ context }) => {
  const session = await fakeSession(context, { access: false, refresh: true });
  const pages = await Promise.all([context.newPage(), context.newPage(), context.newPage()]);
  await Promise.all(pages.map((page) => page.goto("/clientes")));
  for (const page of pages) await expect(heading(page, "Clientes")).toBeVisible();
  // A browser may show the note of one tab to the next a moment late, and that one refreshes again: it costs a request, and
  // nobody leaves. Every tab doing it, or two at once, is a defect.
  expect(session.mostAtOnce).toBe(1);
  expect(session.refreshes).toBeLessThan(pages.length);
  session.access = false;
  await Promise.all(pages.map((page) => page.reload()));
  for (const page of pages) await expect(heading(page, "Clientes")).toBeVisible();
});

async function openAnaAudit(page: Page, context: BrowserContext) {
  const session = await fakeSession(context, { access: true, refresh: true });
  const record = {
    id: "0193e0a0-0000-7000-8000-000000000005",
    actor_id: owner.id,
    channel: "web",
    action: "created",
    entity: "registro-da-ana",
    entity_id: "0193e0a0-0000-7000-8000-000000000006",
    changes: {},
    occurred_at: "2026-12-21T17:05:00Z",
  };
  await context.route("**/api/audit-records?**", (route) =>
    session.user === owner
      ? route.fulfill({ json: { data: [record], meta: { page: 1, per_page: 20, total: 1 } } })
      : route.fulfill({ status: 403, json: { error: { code: "forbidden", message: "Sem permissão" } } }),
  );
  await page.goto("/configuracoes/auditoria");
  const rows = page.getByText(record.entity).filter({ visible: true });
  await expect(rows).toHaveCount(1);
  return { session, rows };
}

test("two tabs open with an ended access where the browser blocks localStorage and the notices between tabs", async ({ page, context }) => {
  const session = await fakeSession(context, { access: false, refresh: true });
  await context.addInitScript(() => {
    Object.defineProperty(window, "localStorage", {
      get: () => {
        throw new DOMException("Denied", "SecurityError");
      },
    });
    window.BroadcastChannel = class extends BroadcastChannel {
      constructor(name: string) {
        super(name);
        throw new DOMException("Denied", "SecurityError");
      }
    };
  });
  const second = await context.newPage();
  await Promise.all([page.goto("/configuracoes"), second.goto("/configuracoes")]);
  for (const tab of [page, second]) {
    await expect(tab.getByText("Ana Exemplo").filter({ visible: true }).first()).toBeVisible();
    await expect(tab).toHaveURL("/configuracoes");
  }
  expect(session.mostAtOnce).toBe(1);
});

test("an open page drops Ana's data when she leaves and Bia signs in in a second tab", async ({ page, context }) => {
  const { rows } = await openAnaAudit(page, context);
  const second = await context.newPage();
  await second.goto("/configuracoes");
  const signedOut = page.waitForResponse(
    (response) => response.url().endsWith("/api/sessions/refresh") && page.url().endsWith("/entrar"),
  );
  await second.getByRole("button", { name: "Sair" }).click();
  await expect(second).toHaveURL("/entrar");
  await expect(rows).toHaveCount(0);
  await signedOut;

  await second.getByLabel("E-mail").fill(bia.email);
  await second.getByLabel("Senha", { exact: true }).fill(password);
  await second.keyboard.press("Enter");
  await expect(second).toHaveURL("/");
  await page.goto("/configuracoes");
  await expect(page.getByText("Bia Exemplo")).toBeVisible();
  await expect(page.getByText("Ana Exemplo")).toHaveCount(0);
});

test("an open page drops Ana's data on focus even if it missed the notice from the other tab", async ({
  page,
  context,
}) => {
  const { session, rows } = await openAnaAudit(page, context);
  session.user = bia;
  await comeBackUntilAt(page, "/");
  await expect(rows).toHaveCount(0);
});

test("a session ended elsewhere closes the page when the person comes back to it", async ({ page, context }) => {
  const session = await fakeSession(context, { access: true, refresh: true });
  await page.goto("/configuracoes/plano");
  await expect(heading(page, "Plano e uso")).toBeVisible();
  session.access = session.refresh = false;
  await comeBackUntilAt(page, "/entrar?aviso=sessao-encerrada&voltar=%2Fconfiguracoes%2Fplano");
  await expect(page.getByText("Sua sessão terminou. Entre de novo.")).toBeVisible();
});

for (const width of [360, 1280]) {
  for (const typed of [true, false]) {
    test(`a session ended elsewhere ${typed ? "says" : "does not say"} that a text was lost at ${width}px`, async ({
      page,
      context,
    }) => {
      const session = await fakeSession(context, { access: true, refresh: true });
      await context.route("**/api/profile", (route) => route.fulfill({ json: { data: savedProfile } }));
      await page.setViewportSize({ width, height: 800 });
      await page.goto("/configuracoes/perfil?etapa=creci");
      const role = page.getByRole("textbox", { name: "Cargo" });
      await expect(role).toHaveValue("Corretora");
      // Without the text, the field is still visited: only what changed counts.
      await role.click();
      if (typed) await role.fill("Gerente inventada");
      session.access = session.refresh = false;
      await comeBackUntilAt(page, "/entrar?aviso=sessao-encerrada&voltar=%2Fconfiguracoes%2Fperfil%3Fetapa%3Dcreci");

      await expect(page.getByText("Sua sessão terminou. Entre de novo.")).toBeVisible();
      await expect(page.getByLabel("E-mail")).toBeEnabled();
      const notice = page.locator("[data-sonner-toast]");
      if (!typed) {
        // The page can already answer, and a notice would have come with it.
        await page.waitForTimeout(1_000);
        await expect(notice).toHaveCount(0);
        return;
      }
      await expect(notice).toHaveText(/O que você digitou não foi salvo\./);
      await expectAccessible(page, width);
      // Longer than a notice that goes away by itself.
      await page.waitForTimeout(5_000);
      await expect(notice).toBeVisible();
      await expect(page.getByText("Sua sessão terminou. Entre de novo.")).toBeVisible();
      await notice.getByRole("button", { name: "Fechar" }).click();
      await expect(notice).toHaveCount(0);
      await page.getByLabel("E-mail").fill(owner.email);
      await page.getByLabel("Senha", { exact: true }).fill(password);
      await page.keyboard.press("Enter");
      await expect(page).toHaveURL("/configuracoes/perfil?etapa=creci");
      await expect(role).toHaveValue("Corretora");
      await expect(notice).toHaveCount(0);
    });
  }
}

test("the sign-in form follows the tab order of the spec", async ({ page, context }) => {
  await fakeSession(context, { access: false, refresh: false });
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto("/entrar");
  await expect(page.getByLabel("E-mail")).toBeEnabled();
  await page.getByRole("link", { name: brandName }).focus();
  for (const target of [
    page.getByLabel("E-mail"),
    page.getByLabel("Senha", { exact: true }),
    page.getByRole("button", { name: "Mostrar senha" }),
    page.getByRole("link", { name: "Esqueci minha senha" }),
    page.getByRole("button", { name: "Entrar" }),
    page.getByRole("link", { name: "Fazer cadastro" }),
  ]) {
    await page.keyboard.press("Tab");
    await expect(target).toBeFocused();
  }
  expect((await page.getByRole("button", { name: "Entrar" }).boundingBox())?.height).toBe(44);
});
