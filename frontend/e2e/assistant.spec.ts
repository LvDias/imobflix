import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";

type Assistant = components["schemas"]["AssistantDto"];

const path = "/configuracoes/ajuda-com-ia";
const off: Assistant = {
  status: "off",
  text_version: 1,
  accepted: false,
  can_manage: true,
  has_conversations: false,
  enabled_at: null,
  enabled_by_name: null,
  personal_books: null,
  used_percent: null,
};

async function serve(page: Page, given: Partial<Assistant> = {}) {
  const api = { assistant: { ...off, ...given }, sent: [] as unknown[] };
  const workspaces = [{ ...owner.workspaces![0], name: `Imobiliária ${"Exemplo".repeat(9)} Ltda.` }];
  await page.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, workspaces } } }));
  await page.route("**/api/assistant", (route) => {
    if (route.request().method() === "PUT") {
      const body = route.request().postDataJSON();
      api.sent.push(body);
      api.assistant = { ...api.assistant, status: body.enabled ? "on" : "off" };
    }
    return route.fulfill({ json: { data: api.assistant } });
  });
  await page.route("**/api/assistant/acceptances", (route) => {
    api.sent.push(route.request().postDataJSON());
    api.assistant = { ...api.assistant, accepted: true };
    return route.fulfill({ status: 204 });
  });
  return api;
}

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true }).filter({ visible: true });
const shot = (page: Page, name: string, fullPage = true) =>
  process.env.SHOTS ? page.screenshot({ path: `${process.env.SHOTS}/${name}.png`, fullPage }) : undefined;

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    const at = `${width}-${colorScheme}`;
    test(`the page and the notice have no axe violations at ${at}`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      const api = await serve(page);
      await page.goto(path);
      await button(page, "Ligar para a conta").click();
      await expect(page.getByText("Marque para ligar a Ajuda com IA.")).toBeVisible();
      await expectAccessible(page, width);
      await shot(page, `desligada-${at}`);

      api.assistant.status = "new_text";
      await page.reload();
      await expect(page.getByText("O texto mudou. Leia e aceite para continuar usando.")).toBeVisible();
      await expectAccessible(page, width);
      await shot(page, `texto-novo-${at}`);

      await page.getByRole("checkbox").click();
      await button(page, "Ligar para a conta").click();
      await expect(page.getByRole("heading", { name: "Situação" })).toBeFocused();
      await expectAccessible(page, width);
      await shot(page, `ligada-${at}`);

      await button(page, "Ajuda com IA").click();
      await expect(page.getByRole("heading", { name: "Antes de começar" })).toBeFocused();
      await expectAccessible(page, width);
      await shot(page, `aviso-${at}`, false);
      await button(page, "Continuar").click();
      await expect(page.getByText("Disponível em breve")).toBeVisible();
      await expectAccessible(page, width);
      expect(api.sent).toEqual([{ enabled: true, text_version: 1 }, { text_version: 1 }]);
    });
  }
}

test("an account without the chat sees nothing, not even at its address", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto("/configuracoes");
  await expect(page.getByRole("link", { name: /^Auditoria/ })).toBeVisible();
  await button(page, "Mais").click();
  await expect(page.getByRole("dialog", { name: "Mais opções" })).toBeVisible();
  await expect(page.getByText("Ajuda com IA")).toHaveCount(0);
  await page.goto(path);
  await expect(page.getByRole("heading", { level: 1, name: "Página não encontrada" })).toBeVisible();
  await expect(page.locator("main")).toHaveCount(1);
  await expect(page).toHaveTitle("Página não encontrada · Imobflix");
  await page.getByRole("link", { name: "Ir para o Início" }).click();
  await expect(page).toHaveTitle("Início · Imobflix");
});

test("the entry is right above Configurações, and Esc gives the focus back to it", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await serve(page, { status: "on" });
  await page.goto("/");
  const entry = button(page, "Ajuda com IA");
  await entry.focus();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("navigation").getByRole("link", { name: "Configurações" })).toBeFocused();
  const [above, below] = await Promise.all([entry.boundingBox(), page.locator(":focus").boundingBox()]);
  expect(below!.y - (above!.y + above!.height)).toBeLessThan(24);
  await entry.press("Enter");
  await expect(page.getByRole("heading", { name: "Antes de começar" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(entry).toBeFocused();
});

test("the whole text opens from the notice, on the phone, and the sheet leaves", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await serve(page, { status: "on", can_manage: false });
  await page.goto("/");
  await button(page, "Mais").click();
  await page.getByRole("dialog", { name: "Mais opções" }).getByRole("button", { name: "Ajuda com IA" }).click();
  await expect(page.getByRole("heading", { name: "Antes de começar" })).toBeFocused();
  await page.getByRole("link", { name: "Ler o texto completo" }).click();
  await expect(page).toHaveURL(new RegExp(`${path}$`));
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByRole("heading", { level: 1, name: "Ajuda com IA" })).toBeFocused();
  await expect(button(page, "Desligar")).toHaveCount(0);
  await expect(page).toHaveTitle("Configurações · Imobflix");
  await page.getByRole("main").getByRole("link", { name: "Configurações" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Configurações" })).toBeVisible();
  await expect(page).toHaveTitle("Configurações · Imobflix");
});

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    for (const status of ["off", "on"] as const) test(`the conversations while the chat is ${status}, before going on in the text, have no axe violations at ${width}-${colorScheme}`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await serve(page, { status, can_manage: false, has_conversations: true });
      const at = "2026-12-23T17:05:00Z";
      const dates = { created_at: at, last_message_at: at };
      const closed = { id: "fechada", status: "read_only", read_only_reason: "personal_book", ...dates };
      const lost = { id: "perdida", status: "unavailable", read_only_reason: null, created_at: null, last_message_at: null };
      await page.route("**/api/assistant/conversations?*", (route) =>
        route.fulfill({ json: { data: [closed, lost], meta: { page: 1, per_page: 20, total: 2 } } }),
      );
      const messages = [
        { id: "1", author: "person", text: "Quanto gastei?", created_at: at },
        { id: "2", author: "assistant", text: `Total: ${"1234567890".repeat(12)}`, created_at: at },
      ];
      await page.route("**/api/assistant/conversations/fechada", (route) =>
        route.fulfill({ json: { data: { ...closed, messages } } }),
      );
      await page.goto("/");
      await button(page, "Ajuda com IA").click();
      if (status === "on") await button(page, "Conversas").click();
      await expect(page.getByRole("heading", { name: "Suas conversas" })).toBeFocused();
      const toText = button(page, "Ler as informações");
      await expect(toText).toHaveCount(status === "on" ? 1 : 0);
      await expect(page.getByText("Conversa indisponível")).toBeVisible();
      await expectAccessible(page, width);
      await shot(page, `conversas-${status}-${width}-${colorScheme}`, false);
      await page.getByRole("button", { name: /^Conversa de/ }).click();
      await expect(page.getByText(/^Esta conversa usou o seu financeiro pessoal/)).toBeVisible();
      await expectAccessible(page, width);
      await shot(page, `conversa-${status}-${width}-${colorScheme}`, false);
    });
  }
}
