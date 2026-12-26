import type { BrowserContext, Page, Route } from "@playwright/test";
import { brandName } from "../lib/brand";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { openSecurityRow, openSecurityRows, rowButton, touchEveryRow } from "./security-rows";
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
    dataCopyAt: null as string | null,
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
  await context.route("**/api/assistant/conversations?*", (route) =>
    route.fulfill({ json: { data: [], meta: { page: 1, per_page: 1, total: 2 } } }),
  );
  await context.route("**/api/me/data-copy", (route) =>
    route.request().method() === "GET"
      ? route.fulfill({ json: { data: { available_at: api.dataCopyAt } } })
      : route.fulfill({ contentType: "application/zip", body: "PK" }),
  );
  await context.route("**/api/contact-changes/*", (route) => refuse(route, 502, "external_service_error"));
  return api;
}

async function withConversations(context: BrowserContext) {
  const assistant = {
    status: "on",
    text_version: 1,
    accepted: true,
    can_manage: true,
    has_conversations: true,
    used_percent: null,
    enabled_at: null,
    enabled_by_name: null,
    personal_books: null,
  } satisfies Partial<Schemas["AssistantDto"]>;
  await context.route("**/api/assistant", (route) => route.fulfill({ json: { data: assistant } }));
}

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const heading = (page: Page, name: string | RegExp) => page.getByRole("heading", { name });

const shot = (page: Page, name: string) =>
  process.env.SHOTS ? page.screenshot({ path: `${process.env.SHOTS}/${name}.png`, fullPage: true }) : undefined;

async function openPage(page: Page, width = 360, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto("/configuracoes/seguranca");
  await expect(rowButton(page, "Aparelhos conectados")).toHaveAccessibleName(/com este$/);
}

async function openPageRows(...options: Parameters<typeof openPage>) {
  await openPage(...options);
  await openSecurityRows(options[0]);
  await expect(options[0].getByText("Em uso agora")).toBeVisible();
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
      await openPageRows(page, width, colorScheme);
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

      await expect(button(page, "Desativar")).toHaveAccessibleDescription("Antes, confirme o código do celular ou cancele.");
      await button(page, "Cancelar").click();
      await button(page, "Desativar").click();
      await button(page, "Usar um código de recuperação").click();
      await expectAccessible(page, width);

      await button(page, "Preparar o arquivo").click();
      await expect(page.getByLabel("Senha atual")).toBeFocused();
      await expect(page.getByText(/^As conversas da Ajuda com IA não vão/)).toBeVisible();
      await button(page, "Baixar arquivo").click();
      await expect(page.getByText("Preencha este campo.")).toHaveCount(2);
      await expectAccessible(page, width);
      await shot(page, `own-data-${width}-${colorScheme}`);
      await button(page, "Cancelar").click();
      await expect(button(page, "Preparar o arquivo")).toBeFocused();
      api.dataCopyAt = "2026-12-25T17:05:00Z";
      await button(page, "Preparar o arquivo").click();
      await expect(page.getByText("Disponível a partir de 25/12/2026 14:05.")).toBeVisible();
      await expectAccessible(page, width);
      await shot(page, `own-data-held-${width}-${colorScheme}`);
      await button(page, "Fechar").click();

      await button(page, "Encerrar todas as sessões").click();
      await expect(button(page, "Cancelar").last()).toBeFocused();
      await expectAccessible(page, width);
    });

    test(`turning two-step verification on has no axe violations at ${width}px ${colorScheme}`, async ({
      page,
      context,
    }) => {
      await mockSecurity(context);
      await openPageRows(page, width, colorScheme);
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
      await openPageRows(page, width, colorScheme);
      await context.route("**/api/two-factor", () => {});
      await context.route("**/api/sessions?**", (route) => refuse(route, 422));
      await page.reload();
      await expect(page.getByText("Não foi possível carregar suas sessões.")).toBeVisible();
      await expect(rowButton(page, "Verificação em duas etapas")).toHaveAccessibleName(/ Carregando…$/);
      await openSecurityRow(page, "Verificação em duas etapas");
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
  await openPageRows(page);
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
  await openPageRows(page, 1280);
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
  await openPageRows(page, 1280);
  await button(page, "Ativar").click();
  await page.getByLabel("Senha atual").fill("senha");
  await page.keyboard.press("Enter");
  await expect(heading(page, /^Etapa 2/)).toBeVisible();
  await page.getByRole("link", { name: "Clientes", exact: true }).filter({ visible: true }).click();
  await expect(page).toHaveURL("/clientes");
  await expect.poll(() => page.content()).not.toContain(secret);
  await page.goBack();
  await expect(rowButton(page, "Verificação em duas etapas")).toHaveAttribute("aria-expanded", "false");
  await openSecurityRow(page, "Verificação em duas etapas");
  await expect(button(page, "Ativar")).toBeVisible();
  await expect(heading(page, /^Etapa/)).toHaveCount(0);
});

test("ending all sessions leads to the sign-in page with the notice", async ({ page, context }) => {
  await mockSecurity(context);
  await openPageRows(page);
  let ended = false;
  await context.route("**/api/me", (route) => (ended ? refuse(route, 401) : route.fulfill({ json: { data: owner } })));
  await context.route("**/api/sessions/refresh", (route) => refuse(route, 401));
  await context.route("**/api/sessions", (route) => {
    ended = true;
    return route.fulfill({ status: 204 });
  });
  await button(page, "Encerrar todas as sessões").click();
  await button(page, "Encerrar todas").click();
  await expect(page).toHaveURL("/entrar?aviso=sessoes-encerradas");
  await expect(page.getByText("Todas as sessões foram encerradas.")).toBeVisible();
});

for (const way of ["another form open", "another page"] as const) {
  test(`ending all sessions after a change of e-mail leads to the sign-in page, with ${way}`, async ({ page, context }) => {
    await mockSecurity(context);
    await context.route("**/api/contact-changes/email", (route) =>
      route.fulfill({ json: { data: { address: "nova@exemplo.com", code_expires_at: "2099-01-01T00:00:00Z", resend_available_at: null } } }),
    );
    await context.route("**/api/contact-changes/email/confirm", (route) =>
      route.fulfill({ json: { data: { email: "nova@exemplo.com", phone: owner.phone } } }),
    );
    await openPageRows(page, 360);
    let isOver = false;
    let end = () => {};
    const answered = new Promise<void>((resolve) => (end = resolve));
    await context.route("**/api/me", (route) => (isOver ? refuse(route, 401) : route.fulfill({ json: { data: owner } })));
    await context.route("**/api/sessions/refresh", (route) => refuse(route, 401));
    await context.route("**/api/sessions", async (route) => {
      await answered;
      isOver = true;
      await route.fulfill({ status: 204 });
    });
    await button(page, "Alterar e-mail").click();
    await page.getByLabel("Novo e-mail").fill("nova@exemplo.com");
    await page.getByLabel("Senha atual").fill("senha");
    await page.keyboard.press("Enter");
    await page.getByLabel("Código do e-mail").fill("123456");
    await page.keyboard.press("Enter");
    await expect(page.getByText("Avisamos no seu e-mail anterior.")).toBeVisible();
    const row = page.getByRole("region", { name: "E-mail e celular" });
    await row.getByRole("button", { name: "Encerrar todas as sessões" }).click();
    await button(page, "Encerrar todas").click();
    await expect(row.getByRole("button", { name: "Encerrando…" })).toBeVisible();
    if (way === "another form open") {
      await button(page, "Alterar celular").click();
      await expect(page.getByLabel("Novo celular com DDD")).toBeVisible();
    } else {
      await page.getByRole("link", { name: "Ver atividade" }).click();
      await expect(page).toHaveURL(/\/atividade$/);
    }
    end();
    await expect(page).toHaveURL("/entrar?aviso=sessoes-encerradas");
  });
}

for (const colorScheme of ["light", "dark"] as const) {
  test(`the doubt about all the sessions stays at 360px ${colorScheme}, off the bottom bar and with its button in reach`, async ({
    page,
    context,
  }) => {
    await mockSecurity(context);
    await context.route("**/api/sessions", (route) => route.abort());
    await openPageRows(page, 360, colorScheme);
    await page.setViewportSize({ width: 360, height: 640 });
    await button(page, "Encerrar todas as sessões").click();
    await button(page, "Encerrar todas").click();
    const notice = page.locator("[data-sonner-toast]");
    await expect(notice).toContainText(
      "Não deu para confirmar se as sessões foram encerradas. Verifique sua conexão e confira em Aparelhos conectados: se ainda houver outras, encerre de novo.",
    );
    // Longer than a notice that leaves by itself.
    await page.waitForTimeout(6_000);
    const close = notice.getByRole("button", { name: "Fechar" });
    for (const part of [notice, close]) await expect(part).toBeInViewport({ ratio: 0.999 });
    expect(await notice.evaluate((element) => element.scrollWidth <= element.clientWidth)).toBe(true);
    const bar = page.getByRole("navigation", { name: "Principal" }).filter({ visible: true });
    const box = (await notice.boundingBox())!;
    expect(box.y + box.height).toBeLessThanOrEqual((await bar.boundingBox())!.y);
    await expectAccessible(page, 360);
    await close.click();
    await expect(notice).toHaveCount(0);
    await expect(button(page, "Encerrar todas as sessões")).toBeEnabled();
  });
}

test("buttons are 44px tall and full width at 360px", async ({ page, context }) => {
  await mockSecurity(context);
  await openPageRows(page);
  for (const name of ["Alterar e-mail", "Alterar senha", "Ativar", "Sair", "Encerrar todas as sessões"]) {
    expect(await button(page, name).boundingBox()).toMatchObject({ height: 44, width: 294 });
  }
  await button(page, "Alterar senha").click();
  expect(await button(page, "Cancelar").boundingBox()).toMatchObject({ height: 44, width: 294 });
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`the copy of the own data fits in 320px ${colorScheme}, and leads to the conversations`, async ({ page, context }) => {
    const api = await mockSecurity(context);
    api.twoFactor = { enabled: true, recovery_codes_left: 2 };
    await withConversations(context);
    await context.route("**/api/me/data-copy", (route) =>
      route.request().method() === "GET" ? route.fallback() : route.abort("connectionreset"),
    );
    await openPageRows(page, 320, colorScheme);
    await button(page, "Preparar o arquivo").click();
    await page.getByLabel("Senha atual").fill("senha");
    await page.getByLabel("Código do aplicativo").fill("123456");
    await page.keyboard.press("Enter");
    await expect(page.getByText(/^O arquivo não chegou\. Tente de novo\./)).toBeVisible();
    await expectAccessible(page, 320);
    await shot(page, `own-data-320-${colorScheme}`);

    await button(page, "Leia lá").click();
    await expect(heading(page, "Suas conversas")).toBeFocused();
    await expectAccessible(page, 320);
    await page.keyboard.press("Escape");
    await expect(button(page, "Leia lá")).toBeFocused();
    await expect(page.getByLabel("Senha atual")).toHaveValue("senha");
    await button(page, "Cancelar").click();

    api.dataCopyAt = "2026-12-25T17:05:00Z";
    await button(page, "Preparar o arquivo").click();
    await expect(page.getByText("Disponível a partir de 25/12/2026 14:05.")).toBeVisible();
    await expectAccessible(page, 320);
  });
}

test("the focus goes to the title when the form closes under the conversations", async ({ page, context }) => {
  await mockSecurity(context);
  await withConversations(context);
  let arrive = () => {};
  const arrived = new Promise<void>((resolve) => (arrive = resolve));
  await context.route("**/api/me/data-copy", async (route) => {
    if (route.request().method() !== "GET") await arrived;
    await route.fallback();
  });
  await openPageRows(page, 1280);
  await button(page, "Preparar o arquivo").click();
  await page.getByLabel("Senha atual").fill("senha");
  await page.keyboard.press("Enter");
  await expect(button(page, "Preparando…")).toBeVisible();
  await button(page, "Leia lá").click();
  await expect(heading(page, "Suas conversas")).toBeFocused();
  arrive();
  await expect(page.getByText("Arquivo baixado. Avisamos no seu e-mail.")).toBeVisible();
  await expect(page.getByText("Leia lá")).toHaveCount(0);
  await expect(heading(page, "Suas conversas")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(heading(page, "Segurança").first()).toBeFocused();
});

test("the copy of the own data is saved as a file, and nothing of it stays in the address", async ({ page, context }) => {
  await mockSecurity(context);
  await openPageRows(page);
  await button(page, "Preparar o arquivo").click();
  await page.getByLabel("Senha atual").fill("senha");
  const saved = page.waitForEvent("download");
  await page.keyboard.press("Enter");
  expect((await saved).suggestedFilename()).toBe("meus-dados-imobflix.zip");
  await expect(page.getByText("Arquivo baixado. Avisamos no seu e-mail.")).toBeVisible();
  await expect(button(page, "Preparar o arquivo")).toBeFocused();
  await expect(page).toHaveURL("/configuracoes/seguranca");
});

type Answer = {
  path: string;
  landing: string;
  width: number;
  refusal?: (route: Route) => unknown;
  holdsReads?: boolean;
};

/** Opens the chat while the answer of `path` is on its way, and lets it arrive. */
async function answerUnderTheChat(
  { page, context }: { page: Page; context: BrowserContext },
  { path, landing, refusal, width, holdsReads = false }: Answer,
  send: () => Promise<void>,
) {
  await mockSecurity(context);
  await withConversations(context);
  let arrive = () => {};
  const arrived = new Promise<void>((resolve) => (arrive = resolve));
  await openPageRows(page, width);
  await context.route(path, async (route) => {
    if (route.request().method() === "GET" && !holdsReads) return route.fallback();
    await arrived;
    return refusal ? refusal(route) : route.fallback();
  });
  await send();
  // Nothing is touched inside the chat: only then its own focus trap is not armed yet.
  const entry = button(page, "Ajuda com IA").filter({ visible: true });
  await entry.click();
  const focused = page.getByRole("dialog", { name: "Ajuda com IA" }).locator(":focus");
  await expect(focused).toHaveCount(1);
  arrive();
  await expect(page.getByText(landing)).toBeVisible();
  await expect(focused).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(entry).toBeFocused();
  await expect(page.getByText(landing)).toBeVisible();
}

const wrongPassword = (route: Route) =>
  refuse(route, 422, "validation_error", "current_password", "Senha incorreta.");
const wrongCode = (route: Route) => refuse(route, 422, "code_invalid", "code");
const wrongCodeText = "Código incorreto. Confira também se o horário do celular está certo.";

for (const width of [360, 1280]) {
  for (const { answer, path, landing, refusal } of [
    { answer: "the key", path: "**/api/two-factor", landing: "Etapa 2 de 4: adicione ao aplicativo" },
    { answer: "a wrong password", path: "**/api/two-factor", landing: "Senha incorreta.", refusal: wrongPassword },
    {
      answer: "the recovery codes",
      path: "**/api/two-factor/confirm",
      landing: "Etapa 4 de 4: guarde os códigos de recuperação",
    },
    { answer: "a wrong code", path: "**/api/two-factor/confirm", landing: wrongCodeText, refusal: wrongCode },
    {
      answer: "an expired setup",
      path: "**/api/two-factor/confirm",
      landing: "Esta ativação não vale mais. Comece de novo.",
      refusal: (route: Route) => refuse(route, 409, "conflict"),
    },
  ]) {
    test(`${answer} arriving under the open chat leaves the focus in it at ${width}px`, async ({ page, context }) => {
      await answerUnderTheChat({ page, context }, { path, landing, refusal, width }, async () => {
        await button(page, "Ativar").click();
        await page.getByLabel("Senha atual").fill("senha");
        await page.keyboard.press("Enter");
        if (!path.endsWith("/confirm")) return;
        await button(page, "Continuar").click();
        await page.getByLabel("Código do aplicativo").fill("123456");
        await page.keyboard.press("Enter");
      });
    });
  }

  for (const { form, path, fields } of [
    { form: "Alterar senha", path: "**/api/password", fields: { "Nova senha": "Senha-Inventada-9" } },
    { form: "Alterar e-mail", path: "**/api/contact-changes/email", fields: { "Novo e-mail": "nova@exemplo.com" } },
    { form: "Alterar celular", path: "**/api/contact-changes/phone", fields: { "Novo celular com DDD": "62900000009" } },
    { form: "Preparar o arquivo", path: "**/api/me/data-copy", fields: {} },
  ]) {
    test(`${form}: a wrong password under the open chat leaves the focus in it at ${width}px`, async ({ page, context }) => {
      const answer = { path, landing: "Senha incorreta.", refusal: wrongPassword, width };
      await answerUnderTheChat({ page, context }, answer, async () => {
        await button(page, form).click();
        for (const [label, value] of Object.entries(fields)) await page.getByLabel(label).fill(value);
        await page.getByLabel("Senha atual").fill("senha");
        await page.keyboard.press("Enter");
      });
    });
  }

  for (const [form, address, code] of [
    ["Alterar e-mail", "Novo e-mail", "Código do e-mail"],
    ["Alterar celular", "Novo celular com DDD", "Código do celular"],
  ] as const) {
    test(`${form}: a wrong code under the open chat leaves the focus in it at ${width}px`, async ({ page, context }) => {
      const answer = { path: "**/api/contact-changes/*/confirm", landing: "Código incorreto.", width };
      const refusal = (route: Route) => refuse(route, 422, "code_invalid", "code", "Código incorreto.");
      await answerUnderTheChat({ page, context }, { ...answer, refusal }, async () => {
        await button(page, form).click();
        await page.getByLabel(address).fill(form === "Alterar e-mail" ? "nova@exemplo.com" : "62900000009");
        await page.getByLabel("Senha atual").fill("senha");
        await page.keyboard.press("Enter");
        await page.getByLabel(code).fill("123456");
        await page.keyboard.press("Enter");
      });
    });
  }

  test(`the own data failing to open under the open chat leaves the focus in it at ${width}px`, async ({ page, context }) => {
    const answer = {
      path: "**/api/me/data-copy",
      landing: "Não foi possível abrir o pedido do arquivo.",
      refusal: (route: Route) => refuse(route, 500),
      holdsReads: true,
      width,
    };
    await answerUnderTheChat({ page, context }, answer, () => button(page, "Preparar o arquivo").click());
  });

  test(`the wait of 24 hours replacing the sent form under the open chat leaves the focus in it at ${width}px`, async ({
    page,
    context,
  }) => {
    let isOnHold = false;
    const answer = {
      path: "**/api/me/data-copy",
      landing: "Disponível a partir de 25/12/2026 14:05.",
      refusal: (route: Route) => {
        isOnHold = true;
        return refuse(route, 429, "data_copy_on_hold");
      },
      width,
    };
    await answerUnderTheChat({ page, context }, answer, async () => {
      await context.route("**/api/me/data-copy", (route) =>
        route.request().method() === "GET" && isOnHold
          ? route.fulfill({ json: { data: { available_at: "2026-12-25T17:05:00Z" } } })
          : route.fallback(),
      );
      await button(page, "Preparar o arquivo").click();
      await page.getByLabel("Senha atual").fill("senha");
      await page.keyboard.press("Enter");
    });
  });
}

const refusedForms: Record<string, { path: string; isOn?: boolean; fields: Record<string, string>; submit: string }> = {
  "Alterar senha": {
    path: "**/api/password",
    fields: { "Senha atual": "senha", "Nova senha": "Senha-Inventada-9" },
    submit: "Alterar senha",
  },
  "Alterar e-mail": {
    path: "**/api/contact-changes/email",
    fields: { "Novo e-mail": "nova@exemplo.com", "Senha atual": "senha" },
    submit: "Enviar código",
  },
  "Alterar celular": {
    path: "**/api/contact-changes/phone",
    fields: { "Novo celular com DDD": "62900000009", "Senha atual": "senha" },
    submit: "Enviar código",
  },
  Ativar: { path: "**/api/two-factor", fields: { "Senha atual": "senha" }, submit: "Continuar" },
  Desativar: {
    path: "**/api/two-factor",
    isOn: true,
    fields: { "Senha atual": "senha", "Código do aplicativo": "123456" },
    submit: "Desativar verificação",
  },
  "Preparar o arquivo": { path: "**/api/me/data-copy", fields: { "Senha atual": "senha" }, submit: "Baixar arquivo" },
};

for (const width of [360, 1280]) {
  for (const [form, { path, isOn = false, fields, submit }] of Object.entries(refusedForms)) {
    test(`${form}: each refusal comes into view with the focus, in one step, and an empty field takes it in one, at ${width}px`, async ({ page, context }) => {
      const api = await mockSecurity(context);
      api.twoFactor = { enabled: isOn, recovery_codes_left: 5 };
      await context.route(path, (route) => (route.request().method() === "GET" ? route.fallback() : refuse(route, 500)));
      await openPageRows(page, width);
      await page.setViewportSize({ width, height: 640 });
      await button(page, form).click();
      for (const [label, value] of Object.entries(fields)) await page.getByLabel(label).fill(value);
      const jumps = await page.evaluateHandle(() => {
        const texts: string[] = [];
        document.addEventListener("focusin", ({ target }) => texts.push((target as HTMLElement).textContent ?? ""));
        return texts;
      });
      for (const turn of [1, 2]) {
        await button(page, submit).focus();
        await jumps.evaluate((texts) => (texts.length = 0));
        await page.keyboard.press("Enter");
        const focused = page.locator(":focus");
        await expect(focused.getByRole("alert"), `refusal ${turn}`).toBeVisible();
        await expect(focused).toBeInViewport({ ratio: 1 });
        expect(await jumps.jsonValue()).toEqual([await focused.textContent()]);
      }
      const password = page.getByLabel("Senha atual");
      await password.fill("");
      await button(page, submit).focus();
      await jumps.evaluate((texts) => (texts.length = 0));
      await page.keyboard.press("Enter");
      await expect(page.getByText("Preencha este campo.")).toBeVisible();
      await expect(password).toBeFocused();
      expect(await jumps.jsonValue()).toHaveLength(1);
    });
  }
}

for (const width of [360, 1280]) {
  test(`a refusal of the form under the open chat leaves the focus in it at ${width}px`, async ({ page, context }) => {
    const answer = {
      path: "**/api/me/data-copy",
      landing: "Não foi possível preparar o arquivo. Tente de novo.",
      refusal: (route: Route) => refuse(route, 500),
      width,
    };
    await answerUnderTheChat({ page, context }, answer, async () => {
      await button(page, "Preparar o arquivo").click();
      await page.getByLabel("Senha atual").fill("senha");
      await page.keyboard.press("Enter");
    });
  });
}

for (const width of [360, 1280]) {
  test(`the code step: a refusal and then an empty field take the focus in one step each at ${width}px`, async ({ page, context }) => {
    await mockSecurity(context);
    await context.route("**/api/two-factor/confirm", (route) => refuse(route, 500));
    await openPageRows(page, width);
    await button(page, "Ativar").click();
    await page.getByLabel("Senha atual").fill("senha");
    await page.keyboard.press("Enter");
    await button(page, "Continuar").click();
    const code = page.getByLabel("Código do aplicativo");
    await code.fill("123456");
    const jumps = await page.evaluateHandle(() => {
      const texts: string[] = [];
      document.addEventListener("focusin", ({ target }) => texts.push((target as HTMLElement).textContent ?? ""));
      return texts;
    });
    const send = async () => {
      await button(page, "Ativar verificação").focus();
      await jumps.evaluate((texts) => (texts.length = 0));
      await page.keyboard.press("Enter");
    };
    await send();
    await expect(page.locator(":focus").getByRole("alert")).toBeInViewport({ ratio: 1 });
    expect(await jumps.jsonValue()).toHaveLength(1);
    await code.fill("");
    await send();
    await expect(page.getByText("Preencha este campo.")).toBeVisible();
    await expect(code).toBeFocused();
    expect(await jumps.jsonValue()).toHaveLength(1);
  });
}

for (const width of [320, 360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the closed rows say their state and nothing else at ${width}px ${colorScheme}`, async ({ page, context }) => {
      const api = await mockSecurity(context);
      api.total = 45;
      api.twoFactor = { enabled: true, recovery_codes_left: 3 };
      await openPage(page, width, colorScheme);
      await expect(rowButton(page, "Verificação em duas etapas")).toHaveAccessibleName(/ Ativada · Restam poucos códigos$/);
      await expect(rowButton(page, "Aparelhos conectados")).toHaveAccessibleName(/ 45, com este$/);
      await expect(page.getByRole("link", { name: "Ver atividade" })).toBeVisible();
      const main = page.getByRole("main");
      for (const text of [owner.email, "Em uso agora", "Alterar", "Página 1"]) await expect(main).not.toContainText(text);
      await expect(main.locator("input")).toHaveCount(0);
      await expectAccessible(page, width);
      await shot(page, `closed-${width}-${colorScheme}`);
      await openSecurityRows(page);
      await expectAccessible(page, width);
      await shot(page, `open-${width}-${colorScheme}`);
    });
  }

  test(`no touch on a row loses the recovery codes at ${width}px`, async ({ page, context }) => {
    await mockSecurity(context);
    await openPage(page, width);
    await openSecurityRow(page, "Verificação em duas etapas");
    await toCodes(page);
    await touchEveryRow(page, page.getByText(recoveryCodes[0]));
    for (const code of recoveryCodes) await expect(page.getByText(code)).toBeVisible();
    await expect(rowButton(page, "Verificação em duas etapas")).toHaveAttribute("aria-disabled", "true");
    await expectAccessible(page, width);
    await shot(page, `codes-${width}`);
    // The page reads again when the person comes back to it, from the authenticator app for instance.
    await context.route("**/api/two-factor", (route) => refuse(route, 422));
    const read = page.waitForResponse("**/api/two-factor");
    await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
    await read;
    await touchEveryRow(page, page.getByText(recoveryCodes[0]));
    for (const code of recoveryCodes) await expect(page.getByText(code)).toBeVisible();
  });

  test(`no touch on a row loses a code that was sent at ${width}px`, async ({ page, context }) => {
    await mockSecurity(context);
    await openPage(page, width);
    await openSecurityRow(page, "E-mail e celular");
    await button(page, "Alterar celular").click();
    await page.getByLabel("Novo celular com DDD").fill("11988887777");
    await page.getByLabel("Senha atual").fill("senha");
    await page.keyboard.press("Enter");
    await page.getByLabel("Código do celular").fill("123");
    await touchEveryRow(page, page.getByLabel("Código do celular"));
    await expect(page.getByLabel("Código do celular")).toBeVisible();
    await expect(page.getByLabel("Código do celular")).toHaveValue("123");
    await shot(page, `code-sent-${width}`);
  });
}

test("the recovery codes are still there after the Back and Forward of the browser, with every other row closed", async ({ page, context }) => {
  await mockSecurity(context);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/configuracoes");
  await page.getByRole("main").getByRole("link", { name: /Segurança/ }).click();
  await openSecurityRow(page, "Senha");
  await openSecurityRow(page, "Verificação em duas etapas");
  await toCodes(page);
  await page.goBack();
  await expect(page).toHaveURL("/configuracoes");
  await page.goForward();
  await expect(page.getByText(recoveryCodes[0])).toBeVisible();
  await expect(rowButton(page, "Senha")).toHaveAttribute("aria-expanded", "false");
  await touchEveryRow(page, page.getByText(recoveryCodes[0]));
  await expect(page.getByText(recoveryCodes[0])).toBeVisible();
});

test("the page of the address opens the devices, on arrival and on the way back, and they can be closed", async ({ page, context }) => {
  const api = await mockSecurity(context);
  api.total = 45;
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/configuracoes/seguranca?pagina=2");
  await expect(page.getByText("Página 2 de 3 · 45 registros")).toBeVisible();
  await page.getByRole("link", { name: "Clientes", exact: true }).filter({ visible: true }).click();
  await expect(page).toHaveURL("/clientes");
  await page.goBack();
  await expect(page.getByText("Página 2 de 3 · 45 registros")).toBeVisible();
  await rowButton(page, "Aparelhos conectados").click();
  await expect(rowButton(page, "Aparelhos conectados")).toHaveAccessibleName(/ 45, com este$/);
  await rowButton(page, "Aparelhos conectados").click();
  await page.getByRole("link", { name: "Configurações", exact: true }).filter({ visible: true }).first().click();
  await page.getByRole("main").getByRole("link", { name: /Segurança/ }).filter({ visible: true }).click();
  await expect(page).toHaveURL("/configuracoes/seguranca");
  await expect(rowButton(page, "Aparelhos conectados")).toHaveAttribute("aria-expanded", "false");
});

test("#senha opens the row with the focus on its title, on arrival and on the open page", async ({ page, context }) => {
  await mockSecurity(context);
  await page.goto("/configuracoes/seguranca#senha");
  await expect(button(page, "Alterar senha")).toBeVisible();
  await expect(heading(page, "Senha")).toBeFocused();
  await page.goto("/configuracoes/seguranca");
  await expect(rowButton(page, "Senha")).toHaveAttribute("aria-expanded", "false");
  await page.evaluate(() => (window.location.hash = "senha"));
  await expect(button(page, "Alterar senha")).toBeVisible();
  await expect(heading(page, "Senha")).toBeFocused();
});
