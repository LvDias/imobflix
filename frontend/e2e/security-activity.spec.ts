import type { BrowserContext, Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { openSecurityRow } from "./security-rows";
import { expect, owner, test } from "./test";

type SecurityEvent = components["schemas"]["SecurityEventDto"];

const kinds = [
  "session_started", "session_ended", "all_sessions_ended", "session_ended_token_reused", "password_changed",
  "password_recovered", "two_factor_enabled", "two_factor_disabled", "recovery_code_used", "email_changed",
  "phone_changed", "profile_changed", "bank_details_changed", "profile_revealed", "marketing_consent_granted", "marketing_consent_withdrawn",
  "data_downloaded", "morning_email_turned_on", "morning_email_turned_off",
] satisfies SecurityEvent["event"][];
const events = kinds.map((event, index) => ({
  id: `0193e0a0-0000-7000-8000-${String(index).padStart(12, "0")}`,
  event,
  channel: "web",
  occurred_at: "2026-12-23T17:05:00Z",
  is_current_session: index === 0,
}));
const refused = (status: number) => ({ status, json: { error: { code: "error", message: "Erro", field: null } } });

// Everything the page may ask for is here; anything else of an account answers 403 and is caught by the test.
async function serve(context: BrowserContext, accounts: (typeof owner)["workspaces"] = undefined, withAccount = false) {
  const api = { list: events, total: events.length, status: 200, ended: false, asked: [] as { path: string; shown?: string }[] };
  await context.route("**/api/**", (route) => {
    const request = route.request();
    const path = `${request.method()} ${new URL(request.url()).pathname.replace("/api/", "")}`;
    api.asked.push({ path, shown: request.headers()["x-workspace-id"] });
    if (api.ended) return route.fulfill(refused(401));
    switch (path) {
      case "GET me":
        return route.fulfill({ json: { data: withAccount ? owner : { ...owner, workspace: null, workspaces: accounts ?? [] } } });
      case "GET opened-invitation":
        return route.fulfill(refused(404));
      case "GET sessions":
        return route.fulfill({
          json: {
            data: [{ id: events[0].id, device: "Chrome no Windows", mobile: false, current: true, last_used_at: events[0].occurred_at }],
            meta: { page: 1, per_page: 20, total: 1 },
          },
        });
      case "GET two-factor":
        return route.fulfill({ json: { data: { enabled: false, recovery_codes_left: 0 } } });
      case "GET marketing-consent":
        return route.fulfill({ json: { data: { granted: false } } });
      case "GET me/rule-acceptances":
        return route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 } } });
      case "PUT password":
        return route.fulfill({ status: 204 });
      case "GET me/security-events":
        return api.status === 200
          ? route.fulfill({ json: { data: api.list, meta: { page: 1, per_page: 20, total: api.total } } })
          : route.fulfill(refused(api.status));
      default:
        return withAccount ? route.fallback() : route.fulfill(refused(403));
    }
  });
  return api;
}

const personRoutes = ["GET me", "GET opened-invitation", "GET sessions", "GET two-factor", "GET marketing-consent", "PUT password", "GET me/security-events", "GET me/rule-acceptances", "GET departures"];
const title = (page: Page, name: string) => page.getByRole("heading", { level: 1, name });
const link = (page: Page, name: string) => page.getByRole("link", { name, exact: true });
const shot = (page: Page, name: string) =>
  process.env.SHOTS ? page.screenshot({ path: `${process.env.SHOTS}/${name}.png`, fullPage: true }) : undefined;

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    const at = `${width}px ${colorScheme}`;
    test(`the activity has no axe violations at ${at}`, async ({ page, context }) => {
      const api = await serve(context, undefined, true);
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto("/configuracoes/seguranca/atividade");
      await expect(page.getByText("Entrada no")).toBeVisible();
      await expectAccessible(page, width);
      await shot(page, `todos ${at}`);
      api.list = [];
      api.total = 0;
      await page.reload();
      await expect(page.getByText("Nenhuma atividade ainda")).toBeVisible();
      await expectAccessible(page, width);
      await shot(page, `vazio ${at}`);
      api.status = 422;
      await page.reload();
      await expect(page.getByText("Não foi possível carregar sua atividade.")).toBeVisible();
      await expectAccessible(page, width);
      await shot(page, `erro ${at}`);
    });

    test(`who has no active account gets to Segurança at ${at}`, async ({ page, context }) => {
      await serve(context, owner.workspaces);
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto("/");
      await expect(title(page, "Escolha uma conta")).toBeVisible();
      await expectAccessible(page, width);
      await shot(page, `escolha ${at}`);
      await link(page, "Segurança do seu acesso").click();
      await openSecurityRow(page, "Aparelhos conectados");
      await expect(page.getByText("Em uso agora")).toBeVisible();
      await expect(page.getByRole("navigation")).toHaveCount(0);
      await expectAccessible(page, width);
      await shot(page, `sem conta ${at}`);
    });
  }
}

for (const [name, accounts, start, back] of [
  ["several accounts", owner.workspaces, "/", "Escolha uma conta"],
  ["no account", [], "/criar-conta", "Falta só este passo"],
] as const) {
  test(`with ${name} and none active, the password is changed and only routes of the person are asked`, async ({ page, context }) => {
    const api = await serve(context, accounts as typeof owner.workspaces);
    await page.goto(start);
    await link(page, "Segurança do seu acesso").click();
    await link(page, "Ver atividade").click();
    await expect(title(page, "Atividade de segurança")).toBeVisible();
    await expect(page.getByText("Entrada no")).toBeVisible();
    await link(page, "Alterar senha").click();
    await expect(page.getByRole("heading", { name: "Senha", exact: true })).toBeFocused();
    await page.getByRole("button", { name: "Alterar senha" }).click();
    await page.getByLabel("Senha atual").fill("Senha-antiga-1");
    await page.getByLabel("Nova senha").fill("Outra-senha-comprida-7");
    await page.getByRole("button", { name: "Alterar senha" }).click();
    await expect(page.getByText("Senha alterada. As outras sessões foram encerradas.")).toBeVisible();
    await link(page, "Voltar").click();
    await expect(title(page, back)).toBeVisible();
    expect(api.asked.filter(({ path, shown }) => shown || !personRoutes.includes(path))).toEqual([]);
    expect(api.asked.map(({ path }) => path)).toContain("PUT password");
  });
}

test("without an active account, a session ended elsewhere drops the page and comes back to it", async ({ page, context }) => {
  const api = await serve(context, owner.workspaces);
  await page.goto("/configuracoes/seguranca");
  await openSecurityRow(page, "Senha");
  await page.getByRole("button", { name: "Alterar senha" }).click();
  await page.getByLabel("Senha atual").fill("Senha-antiga-1");
  await page.getByLabel("Nova senha").fill("Outra-senha-comprida-7");
  api.ended = true;
  await page.getByRole("button", { name: "Alterar senha" }).click();
  await expect(page).toHaveURL("/entrar?aviso=sessao-encerrada&voltar=%2Fconfiguracoes%2Fseguranca");
  await expect(page.getByText(owner.email)).toHaveCount(0);
});
