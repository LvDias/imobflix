import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];

const agency = `Imobiliária ${"Exemplo".repeat(9)} Ltda.`;
const accepted = { text_version: 1, hold_days: 90, accepted_at: "2026-12-01T15:00:00Z" };
const refusedRule = { status: 422, json: { error: { code: "validation_error", field: "hold_days", message: "A regra mudou." } } };

async function serve(page: Page, role: "owner" | "broker", rule: Schemas["AgencyRuleDto"]) {
  const api = { rule, sent: [] as unknown[], list: [] as Schemas["AcceptedRuleDto"][] };
  const workspaces = [{ ...owner.workspaces![0], name: agency, kind: "agency" as const, role }];
  const permissions = role === "owner" ? owner.workspace!.permissions : ["member:read", "customer:read"];
  await page.route("**/api/me", (route) =>
    route.fulfill({ json: { data: { ...owner, workspaces, workspace: { ...owner.workspace, role, permissions } } } }),
  );
  const meta = { page: 1, per_page: 20, total: 2 };
  const people = [{ name: owner.name, role: "owner" }, { name: "Bia Exemplo", role: "broker" }].map((person, index) => ({
    id: `pessoa-${index}`, email: null, finance_granted: false, is_current_user: person.role === role, ...person,
  }));
  await page.route("**/api/members?**", (route) => route.fulfill({ json: { data: people, meta } }));
  await page.route("**/api/invitations?**", (route) => route.fulfill({ json: { data: [], meta: { ...meta, total: 0 } } }));
  await page.route("**/api/agency-rule", (route) => {
    if (route.request().method() === "PUT") {
      api.sent.push(route.request().postDataJSON());
      api.rule = { current: { text_version: 1, ...route.request().postDataJSON() } };
    }
    return route.fulfill({ json: { data: api.rule } });
  });
  await page.route("**/api/agency-rule/acceptances", (route) => {
    const answer = route.request().postDataJSON();
    api.sent.push(answer);
    api.rule = { ...api.rule, accepted: { ...accepted, hold_days: answer.hold_days } };
    return route.fulfill({ json: { data: api.rule } });
  });
  await page.route("**/api/me/rule-acceptances?*", (route) =>
    route.fulfill({ json: { data: api.list, meta: { ...meta, total: api.list.length } } }),
  );
  return api;
}

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const box = (page: Page) => page.getByRole("checkbox", { name: /^Li e aceito esta regra\./ });
const shot = (page: Page, name: string, fullPage = true) =>
  process.env.SHOTS ? page.screenshot({ path: `${process.env.SHOTS}/${name}.png`, fullPage }) : undefined;

async function invite(page: Page) {
  const api = { id: "0193e0a0-0000-7000-8000-0000000000e1", name: agency, rule: { text_version: 1, hold_days: 90 }, sent: [] as unknown[] };
  await page.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, workspace: null, workspaces: [] } } }));
  await page.route("**/api/opened-invitation", (route) =>
    route.fulfill({
      json: { data: { id: api.id, kind: "member", workspace_name: api.name, workspace_kind: "agency", role: "broker", viewer: "recipient", rule: api.rule } },
    }),
  );
  await page.route("**/api/opened-invitation/accept", (route) => {
    const { invitation_id, rule } = route.request().postDataJSON();
    if (invitation_id !== api.id) {
      return route.fulfill({ status: 409, json: { error: { code: "invitation_changed", field: null, message: "Outro convite." } } });
    }
    api.sent.push(rule);
    return rule.hold_days === api.rule.hold_days
      ? route.fulfill({ json: { data: { id: "conta", name: agency, role: "admin" } } })
      : route.fulfill(refusedRule);
  });
  return api;
}

// Up to date, the rule is one closed line.
const ruleLine = (page: Page) => page.getByRole("button", { name: /^Regra da imobiliária Prazo de 90\sdias$/ });

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    const at = `${width}-${colorScheme}`;
    test.describe(at, () => {
      test.beforeEach(async ({ page }) => {
        await page.setViewportSize({ width, height: 800 });
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      });

      test("the invitation has no axe violations", async ({ page }) => {
        await invite(page);
        await page.goto("/convite");
        await button(page, "Aceitar convite").click();
        await expect(box(page)).toBeFocused();
        await expect(page.getByText("Marque a caixa para aceitar o convite.")).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `convite-${at}`);
      });

      test("another invitation opened meanwhile is shown, and nothing is accepted", async ({ page }) => {
        const api = await invite(page);
        await page.goto("/convite");
        await box(page).check();
        api.id = "0193e0a0-0000-7000-8000-0000000000e2";
        api.name = "I".repeat(80);
        await button(page, "Aceitar convite").click();
        const notice = page.getByRole("alert").filter({ hasText: "Nada foi aceito." });
        await expect(notice).toBeVisible();
        await expect(notice).toBeInViewport({ ratio: 1 });
        await expect(notice).toContainText(api.name);
        await expect(box(page)).not.toBeChecked();
        expect(api.sent).toEqual([]);
        await expectAccessible(page, width);
        await shot(page, `outro-convite-${at}`, false);
      });

      test("the deadline of the owner has no axe violations", async ({ page }) => {
        const api = await serve(page, "owner", {});
        await page.goto("/configuracoes/membros");
        await expect(button(page, "Definir prazo")).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `titular-sem-prazo-${at}`);
        api.rule = { current: { text_version: 1, hold_days: 90 } };
        await page.reload();
        await expect(ruleLine(page)).toBeVisible();
        await expect(button(page, "Alterar prazo")).toBeHidden();
        await expectAccessible(page, width);
        await shot(page, `titular-fechada-${at}`);
        await ruleLine(page).click();
        await expect(button(page, "Ler a regra")).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `titular-${at}`);
        await button(page, "Alterar prazo").click();
        await page.getByLabel("Prazo dos negócios retidos, em dias").fill("181");
        await button(page, "Salvar").click();
        await expect(page.getByText("Informe um número inteiro de 1 a 180.")).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `prazo-${at}`, false);
      });

      test("the rule for a broker has no axe violations", async ({ page }) => {
        const api = await serve(page, "broker", { current: { text_version: 1, hold_days: 90 }, accepted });
        await page.goto("/configuracoes/membros");
        await ruleLine(page).click();
        await expect(page.getByText(/^Você aceitou em/)).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `corretor-em-dia-${at}`);
        await button(page, "Ler a regra").click();
        await expect(page.getByRole("dialog")).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `ler-${at}`, false);
        api.rule = { current: { text_version: 1, hold_days: 30 }, accepted };
        await page.reload();
        await expect(button(page, "Ler e aceitar")).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `corretor-prazo-novo-${at}`);
        await button(page, "Ler e aceitar").click();
        await expect(page.getByRole("dialog").getByText("Regra atual")).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `aceitar-${at}`, false);
      });

      test("the accepted rules have no axe violations", async ({ page }) => {
        const api = await serve(page, "broker", { current: { text_version: 1, hold_days: 90 }, accepted });
        await page.goto("/configuracoes/seguranca/regras-aceitas");
        await expect(page.getByText("Nenhuma regra aceita")).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `regras-vazio-${at}`);
        api.list = [90, 1].map((hold_days, index) => ({ ...accepted, hold_days, id: `aceite-${index}`, workspace_name: agency }));
        await page.reload();
        await expect(page.getByText("Prazo de 1 dia · Versão 1")).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `regras-${at}`);
        await page.getByRole("button", { name: /^Ler a regra de/ }).first().click();
        await expect(page.getByRole("dialog", { name: /^Regra aceita em/ })).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `regra-aceita-${at}`, false);
      });
    });
  }
}

test("the invitation shows the deadline that changed while it was open and joins with the new one", async ({ page }) => {
  const api = await invite(page);
  await page.goto("/convite");
  await box(page).check();
  api.rule = { text_version: 1, hold_days: 30 };
  await button(page, "Aceitar convite").click();
  await expect(page.getByText("A regra mudou. Leia de novo antes de aceitar.")).toBeInViewport();
  await expect(page.getByRole("heading", { name: "Negócios retidos: até 30 dias" })).toBeVisible();
  await expect(box(page)).not.toBeChecked();
  await box(page).check();
  await button(page, "Aceitar convite").click();
  await expect(page).not.toHaveURL("/convite");
  expect(api.sent).toEqual([90, 30].map((hold_days) => ({ accepted: true, text_version: 1, hold_days })));
});

test("at 320x256 the new rule is read to the end and accepted by keyboard", async ({ page }) => {
  const api = await serve(page, "broker", { current: { text_version: 1, hold_days: 30 }, accepted });
  await page.setViewportSize({ width: 320, height: 256 });
  await page.goto("/configuracoes/membros");
  await button(page, "Ler e aceitar").focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog").getByRole("heading", { level: 2 })).toBeFocused();
  await expect(async () => {
    await page.keyboard.press("Tab");
    await expect(box(page)).toBeFocused({ timeout: 100 });
  }).toPass({ timeout: 5000 });
  await expect(box(page)).toBeInViewport({ ratio: 1 });
  const covered = await box(page).evaluate((element) => {
    const { x, y, width, height } = element.getBoundingClientRect();
    return !element.contains(document.elementFromPoint(x + width / 2, y + height / 2));
  });
  expect(covered).toBe(false);
  await page.keyboard.press("Space");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(page.getByText("Você aceitou a nova regra, com prazo de 30 dias.")).toBeVisible();
  await expect(page.getByRole("heading", { level: 2, name: "Regra da imobiliária" })).toBeFocused();
  expect(api.sent).toEqual([{ accepted: true, text_version: 1, hold_days: 30 }]);
});

test("who has no active account reads the rules accepted before, from Segurança", async ({ page }) => {
  const api = await serve(page, "broker", {});
  api.list = [{ ...accepted, id: "aceite", workspace_name: agency }];
  await page.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, workspace: null, workspaces: [] } } }));
  const asked: (string | undefined)[] = [];
  page.on("request", (request) => {
    if (request.url().includes("rule-acceptances")) asked.push(request.headers()["x-workspace-id"]);
  });
  await page.goto("/configuracoes/seguranca");
  await page.getByRole("link", { name: "Ver regras" }).click();
  await page.getByRole("button", { name: /^Ler a regra de/ }).click();
  await expect(page.getByRole("dialog").getByRole("heading", { name: "Negócios retidos: até 90 dias" })).toBeVisible();
  expect(asked.length).toBeGreaterThan(0);
  expect(asked.filter(Boolean)).toEqual([]);
});
