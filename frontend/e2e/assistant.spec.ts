import type { Locator, Page } from "@playwright/test";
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

const plain = { has_outside_contact: false, is_interrupted: false, links: [] };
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
      await expect(page.getByText("Como posso ajudar?")).toBeVisible();
      await expectAccessible(page, width);
      expect(api.sent).toEqual([{ enabled: true, text_version: 1 }, { text_version: 1 }]);

      await page.goto(path);
      const accepted = page.getByRole("button", { name: /^O que você precisa saber ?Aceito para a conta/ });
      await expect(accepted).toHaveAttribute("aria-expanded", "false");
      await expect(button(page, "Desligar")).toBeInViewport({ ratio: 1 });
      await expectAccessible(page, width);
      await shot(page, `aceita-${at}`);
      await accepted.press("Enter");
      await expect(page.getByText(/A Ajuda com IA usa o Claude/)).toBeVisible();
      await expectAccessible(page, width);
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
        { ...plain, id: "1", author: "person", text: "Quanto gastei?", created_at: at, answer_to: null },
        { ...plain, id: "2", author: "assistant", text: `Total: ${"1234567890".repeat(12)}`, created_at: at, answer_to: "1" },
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

const at = "2026-12-23T17:05:00Z";
const question = { ...plain, id: "p1", author: "person", text: "Quem ligar hoje? Meu CPF é [CPF oculto]", created_at: at, answer_to: null };
const answer = {
  ...plain,
  id: "r1",
  author: "assistant",
  text: `Ligue para **Bia**.\n\n| Cliente | Telefone | Observação |\n|---|---|---|\n| Bia Exemplo | 11912345678 | ${"palavra ".repeat(12)}|\n\n- um\n- dois\n\nhttps://exemplo.com ${"x".repeat(90)}`,
  created_at: at,
  answer_to: "p1",
  has_outside_contact: true,
  links: [{ href: "/clientes", label: "Ver em Clientes" }],
};

async function serveChat(page: Page, lines: object[]) {
  await serve(page, { status: "on", accepted: true, can_manage: false });
  const stored = { id: "conversa", status: "open", read_only_reason: null, created_at: at, last_message_at: at };
  const messages: object[] = [];
  await page.route("**/api/assistant/conversations/conversa", (route) =>
    route.fulfill({ json: { data: { ...stored, messages } } }),
  );
  await page.route("**/api/assistant/messages", (route) => {
    messages.push(question);
    for (const line of lines) if ("answer" in line) messages.push(line.answer as object);
    const body = lines.map((line) => `${JSON.stringify(line)}\n`).join("");
    return route.fulfill({ contentType: "application/x-ndjson", body });
  });
}
// In view, and with nothing over it.
const expectFree = (target: Locator) =>
  expect
    .poll(() =>
      target.evaluate((node) => {
        const { left, right, top, bottom } = node.getBoundingClientRect();
        return [top + 2, bottom - 2].every((y) =>
          [left + 6, (left + right) / 2, right - 6].every((x) => node.contains(document.elementFromPoint(x, y))),
        );
      }),
    )
    .toBe(true);
/** On a touch screen Enter is a new line, so there the button sends. The focus ends in the field either way. */
async function send(page: Page) {
  if (!(await page.evaluate(() => matchMedia("(pointer: coarse)").matches))) return page.keyboard.press("Enter");
  await button(page, "Enviar").click();
  await page.getByRole("textbox", { name: "Sua pergunta" }).focus();
  // WebKit scrolls to the focus a frame later, which would move who already went to read further up.
  await settled(page);
}

const started = { type: "started", conversation_id: "conversa", question };
const done = { type: "done", answer, is_stored: true };

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`asking has no axe violations at ${width}-${colorScheme}`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await serveChat(page, [started, { type: "lines", text: "Ligue" }, done]);
      await page.goto("/");
      await button(page, "Ajuda com IA").click();
      const field = page.getByRole("textbox", { name: "Sua pergunta" });
      await expect(field).toBeFocused();
      await expectAccessible(page, width);
      await button(page, "Enviar").click();
      await expect(page.getByText("Escreva a sua pergunta.")).toBeVisible();
      await expectAccessible(page, width);
      await field.pressSequentially("Quem ligar hoje?");
      await send(page);
      const list = page.getByRole("region", { name: "Conversa", exact: true });
      await expect(list.getByRole("region", { name: "Tabela: Cliente, Telefone, Observação" })).toBeVisible();
      await expect(list.getByRole("link")).toHaveText(["Ver em Clientes"]);
      await expect(list.getByText("Escondemos um número que parece CPF ou CNPJ.")).toBeVisible();
      await expect(field).toBeFocused();
      expect(await list.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
      await expectAccessible(page, width);
      await shot(page, `resposta-${width}-${colorScheme}`, false);
    });
  }
}

test("an answer that was cut offers to try again", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await serveChat(page, [started, { type: "lines", text: "Só o começo.\n" }]);
  await page.goto("/");
  await button(page, "Ajuda com IA").click();
  await page.getByRole("textbox", { name: "Sua pergunta" }).fill("Quem ligar hoje?");
  await button(page, "Enviar").click();
  await expect(page.getByText("A resposta parou no meio. Tente de novo.")).toBeVisible();
  await expect(page.getByText("Só o começo.")).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Sua pergunta" })).toHaveValue("Quem ligar hoje?");
  await expectAccessible(page, 360);
});

for (const width of [360, 1280]) {
  test(`a question whose answer was lost is asked again with the same id, and answered once, at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await serveChat(page, [started, done]);
    const sent: components["schemas"]["AskAssistantBody"][] = [];
    await page.route("**/api/assistant/messages", (route) => {
      sent.push(route.request().postDataJSON());
      return sent.length === 1 ? route.abort("connectionreset") : route.fallback();
    });
    await page.goto("/");
    await button(page, "Ajuda com IA").click();
    const field = page.getByRole("textbox", { name: "Sua pergunta" });
    await field.fill("Quem ligar hoje?");
    await button(page, "Enviar").click();
    const lost = "A resposta não chegou. Verifique sua conexão e toque em Tentar novamente: isso não conta outra pergunta.";
    await expect(page.getByText(lost)).toBeVisible();
    await expect(field).toHaveValue("Quem ligar hoje?");
    await expectAccessible(page, width);

    await button(page, "Tentar novamente").click();
    const list = page.getByRole("region", { name: "Conversa", exact: true });
    await expect(list.getByRole("link", { name: "Ver em Clientes" })).toBeVisible();
    // Idle again, with the conversation read from the server too.
    await expect(button(page, "Enviar")).toBeVisible();
    await expect(list.getByRole("region", { name: /^Tabela/ })).toHaveCount(1);
    await expect(list.getByText(question.text)).toHaveCount(1);
    await expect(page.getByText(lost)).toHaveCount(0);
    await expect(field).toHaveValue("");
    await expect(field).toBeFocused();
    expect(sent).toHaveLength(2);
    expect(sent[0]!.action_id).toBeTruthy();
    expect(sent[1]).toEqual(sent[0]);
  });

  test(`a question that arrived and has no answer is looked for in the conversations, at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await serve(page, { status: "on", accepted: true, can_manage: false, has_conversations: true });
    const stored = { id: "conversa", status: "open", read_only_reason: null, created_at: at, last_message_at: at };
    await page.route("**/api/assistant/conversations?*", (route) =>
      route.fulfill({ json: { data: [stored], meta: { page: 1, per_page: 20, total: 1 } } }),
    );
    await page.route("**/api/assistant/conversations/conversa", (route) =>
      route.fulfill({ json: { data: { ...stored, messages: [question] } } }),
    );
    const message =
      "A pergunta já chegou, mas ainda não tem resposta. Veja em Conversas em alguns minutos. Se a resposta não aparecer, pergunte de novo: vai contar como outra pergunta.";
    const sent: components["schemas"]["AskAssistantBody"][] = [];
    await page.route("**/api/assistant/messages", (route) => {
      sent.push(route.request().postDataJSON());
      if (sent.length === 1) return route.abort("connectionreset");
      return route.fulfill({ status: 409, json: { error: { code: "answer_in_progress", message, field: null } } });
    });
    await page.goto("/");
    await button(page, "Ajuda com IA").click();
    const field = page.getByRole("textbox", { name: "Sua pergunta" });
    await field.fill("Quem ligar hoje?");
    await button(page, "Enviar").click();
    await button(page, "Tentar novamente").click();
    await expect(page.getByText(message)).toBeVisible();
    await expect(button(page, "Tentar novamente")).toHaveCount(0);
    await expect(field).toHaveValue("");
    await expectAccessible(page, width);
    expect(sent).toHaveLength(2);
    expect(sent[1]).toEqual(sent[0]);

    await button(page, "Conversas").click();
    await page.getByRole("button", { name: /^Conversa de/ }).click();
    await expect(page.getByText(question.text)).toBeVisible();
  });
}

test("on a low screen the whole sheet scrolls, and Enviar stays in reach", async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 256 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await serveChat(page, [started, done]);
  await page.goto("/");
  await button(page, "Ajuda com IA").click();
  const field = page.getByRole("textbox", { name: "Sua pergunta" });
  await expect(field).toBeFocused();
  await expectFree(button(page, "Enviar"));
  await field.fill("Quem ligar hoje?");
  await button(page, "Enviar").click();
  const link = page.getByRole("link", { name: "Ver em Clientes" });
  await expect(link).toBeAttached();
  const list = page.getByRole("region", { name: "Conversa", exact: true });
  await list.evaluate((node) => node.parentElement!.scrollTo(0, 0));
  await expectFree(button(page, "Ir para o fim"));
  await list.focus();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("region", { name: /^Tabela/ })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(link).toBeFocused();
  await expectFree(link);
  await expectFree(button(page, "Enviar"));
  await expectAccessible(page, 320);
});

// A size that comes a frame late would pass before it, and not after.
const settled = (page: Page) =>
  page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(resolve, 100)))));
const long = { ...answer, text: "Uma linha comprida da resposta.\n\n".repeat(60), has_outside_contact: false };

for (const reducedMotion of ["reduce", "no-preference"] as const) {
  test(`the keyboard of the phone leaves the field and the end of a long conversation in view (reduced motion: ${reducedMotion})`, async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await page.emulateMedia({ reducedMotion });
    await serveChat(page, [started, { ...done, answer: long }]);
    await page.goto("/");
    await button(page, "Ajuda com IA").click();
    const field = page.getByRole("textbox", { name: "Sua pergunta" });
    await field.fill("Quem ligar hoje?");
    await button(page, "Enviar").click();
    const link = page.getByRole("link", { name: "Ver em Clientes" });
    await expectFree(link);
    await field.focus();
    for (const height of [400, 800]) {
      await page.setViewportSize({ width: 360, height });
      await settled(page);
      await expectFree(field);
      await expectFree(link);
      await expectFree(button(page, "Enviar"));
    }
  });
}

test("who is reading further up stays there when the conversation changes its size", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 400 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await serveChat(page, [started, { ...done, answer: long }]);
  await page.goto("/");
  await button(page, "Ajuda com IA").click();
  await page.getByRole("textbox", { name: "Sua pergunta" }).fill("Quem ligar hoje?");
  await button(page, "Enviar").click();
  await expectFree(page.getByRole("link", { name: "Ver em Clientes" }));
  const list = page.getByRole("region", { name: "Conversa", exact: true });
  const position = () => list.evaluate((node) => node.parentElement!.scrollTop);
  await list.evaluate((node) => node.parentElement!.scrollTo(0, 100));
  await expect(button(page, "Ir para o fim")).toBeVisible();
  const before = await list.boundingBox();
  await page.setViewportSize({ width: 320, height: 400 });
  await expect.poll(async () => (await list.boundingBox())!.width).toBeLessThan(before!.width);
  await settled(page);
  expect(await position()).toBe(100);
});

const lines = { ...answer, text: Array.from({ length: 60 }, (_, index) => `Linha ${index} ${"palavra ".repeat(9)}`).join("\n\n") };

async function readLine20(page: Page) {
  await serveChat(page, [started, { ...done, answer: lines }]);
  await page.goto("/");
  await button(page, "Ajuda com IA").click();
  await page.getByRole("textbox", { name: "Sua pergunta" }).fill("Quem ligar hoje?");
  await send(page);
  await expectFree(page.getByRole("link", { name: "Ver em Clientes" }));
  const line = page.getByText(/^Linha 20 /);
  await line.evaluate((node) => node.scrollIntoView({ block: "start" }));
  await expect(button(page, "Ir para o fim")).toBeVisible();
  // From the top of the area that scrolls, which is the same with and without the keyboard.
  const position = () =>
    line.evaluate((node) => {
      const area = node.closest("[role=region]")!.parentElement!;
      return Math.round(node.getBoundingClientRect().top - area.getBoundingClientRect().top);
    });
  return { line, position };
}

for (const reducedMotion of ["reduce", "no-preference"] as const) {
  for (const [from, to] of [
    [400, 800],
    [800, 400],
  ]) {
    test(`who is reading further up keeps the place from ${from} to ${to} of height and back (reduced motion: ${reducedMotion})`, async ({ page }) => {
      await page.setViewportSize({ width: 360, height: from });
      await page.emulateMedia({ reducedMotion });
      const { line, position } = await readLine20(page);
      await page.getByRole("region", { name: "Conversa", exact: true }).focus();
      const before = await position();
      for (const height of [to, from]) {
        await page.setViewportSize({ width: 360, height });
        await settled(page);
        await expect.poll(position).toBe(before);
        await expect(line).toBeInViewport();
        await expect(button(page, "Ir para o fim")).toBeVisible();
      }
    });
  }
}

test("turning the phone keeps the place, even with the focus still in the field", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  const { line } = await readLine20(page);
  await expect(page.getByRole("textbox", { name: "Sua pergunta" })).toBeFocused();
  await page.setViewportSize({ width: 800, height: 360 });
  await settled(page);
  await expect(line).toBeInViewport();
  await expect(button(page, "Ir para o fim")).toBeVisible();
  await page.setViewportSize({ width: 360, height: 800 });
  await settled(page);
  await expect(line).toBeInViewport();
});

test("turning the phone keeps the place after an answer arrived further down", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  const { line } = await readLine20(page);
  const release = Promise.withResolvers<void>();
  await page.route("**/api/assistant/messages", async (route) => {
    await release.promise;
    const second = { ...question, id: "p2", text: "E amanhã?" };
    const events = [
      { ...started, question: second },
      { ...done, answer: { ...lines, id: "r2", answer_to: "p2", text: `Segunda resposta\n\n${long.text}` } },
    ];
    return route.fulfill({ contentType: "application/x-ndjson", body: events.map((event) => `${JSON.stringify(event)}\n`).join("") });
  });
  await page.getByRole("textbox", { name: "Sua pergunta" }).fill("E amanhã?");
  await send(page);
  await expect(button(page, "Parar")).toBeVisible();
  await line.evaluate((node) => node.scrollIntoView({ block: "start" }));
  await expect(button(page, "Ir para o fim")).toBeVisible();
  release.resolve();
  await expect(page.getByText("Segunda resposta", { exact: true })).toBeAttached();
  await expect(button(page, "Enviar")).toBeVisible();
  await expect(line).toBeInViewport();
  await page.setViewportSize({ width: 800, height: 360 });
  await settled(page);
  await expect(line).toBeInViewport();
});

test("the conversations keep the focus of who uses the keyboard when they fail to bring more", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await serve(page, { status: "off", can_manage: false, has_conversations: true });
  const all = Array.from({ length: 21 }, (_, index) => {
    const at = `2026-12-${String(23 - index).padStart(2, "0")}T17:05:00Z`;
    return { id: `conversa-${index}`, status: "open", read_only_reason: null, created_at: at, last_message_at: at };
  });
  let fails = true;
  await page.route("**/api/assistant/conversations?*", (route) => {
    const current = Number(new URL(route.request().url()).searchParams.get("page"));
    if (current === 2 && fails) return route.fulfill({ status: 404, json: {} });
    const data = all.slice((current - 1) * 20, current * 20);
    return route.fulfill({ json: { data, meta: { page: current, per_page: 20, total: all.length } } });
  });
  await page.goto("/");
  await button(page, "Ajuda com IA").click();
  await expect(page.getByRole("heading", { name: "Suas conversas" })).toBeFocused();
  await button(page, "Carregar mais").focus();
  await page.keyboard.press("Enter");
  const again = page.getByRole("alert").filter({ hasText: "Não foi possível carregar mais." }).getByRole("button");
  await expect(again).toBeFocused();
  await expectAccessible(page, 360);
  fails = false;
  await page.keyboard.press("Enter");
  await expect(page.getByRole("listitem").filter({ hasText: "Conversa de 03/12/2026" })).toBeFocused();
  await expect(again).toBeHidden();
});
