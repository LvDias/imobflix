import type { BrowserContext, Page, Route } from "@playwright/test";
import { answerTo } from "./answer-to";
import { expectAccessible } from "./axe";
import { expectNothingLost, largeText } from "./large-text";
import { expect, owner, test } from "./test";

// The server of the pages asks who is of the team, out of the reach of Playwright: `app/(platform)/api-de-exemplo` answers by the cookie.
const signInAs = (context: BrowserContext, access: string) =>
  context.addCookies([
    { name: "__Host-access", value: access, domain: "localhost", path: "/", secure: true, httpOnly: true, sameSite: "Lax" },
  ]);

test.skip(({ browserName }) => browserName === "webkit", "WebKit keeps a `__Host-` cookie only over https.");

const number = "98765-F";
const ana = "0193e0a0-0000-7000-8000-0000000000a1";
const bia = "0193e0a0-0000-7000-8000-0000000000b1";
const casePath = `/equipe/creci/${ana}`;
const photo = Buffer.from("UklGRiIAAABXRUJQVlA4IBYAAAAwAQCdASoBAAEADsD+JaQAA3AAAAAA", "base64");
const asked = { creci_number: number, creci_state: "GO", occurred_at: "2026-12-26T17:05:00Z" };

const rowOf = (user_id: string, full_name: string) => ({
  user_id,
  full_name,
  is_own: false,
  state: "waiting",
  creci_number: number,
  creci_state: "GO",
  creci_type: "individual",
  asked_at: asked.occurred_at,
});

const refuse = (route: Route, status: number, code: string, field: string | null = null) =>
  route.fulfill({ status, json: { error: { code, message: "Erro", field } } });

async function openTeam(context: BrowserContext, { isInside = false } = {}) {
  await signInAs(context, "da-equipe");
  const team = { isInside, looks: 0, reads: 0, rows: [rowOf(ana, "Ana Exemplo"), rowOf(bia, "Bia Exemplo")], sent: [] as unknown[] };
  const entry = () => ({
    has_two_factor: true,
    entered_until: team.isInside ? new Date(Date.now() + 4 * 3_600_000).toISOString() : null,
  });
  await context.route("**/api/platform/**", (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname.replace("/api/platform", "");
    if (path === "/entry") return route.fulfill({ json: { data: entry() } });
    if (path === "/entries") {
      if (request.postDataJSON().code === "000000") return refuse(route, 422, "validation_error", "code");
      team.isInside = true;
      return route.fulfill({ json: { data: entry() } });
    }
    if (!team.isInside) return refuse(route, 403, "platform_entry_required");
    if (path === "/creci-checks") {
      const isWaiting = new URL(request.url()).searchParams.get("list") === "waiting";
      const data = isWaiting ? team.rows : [];
      return route.fulfill({
        json: { data, counts: { waiting: team.rows.length, due: 0 }, meta: { page: 1, per_page: 20, total: data.length } },
      });
    }
    if (path === "/creci-checks/search") return route.fulfill({ json: { data: [] } });
    if (path.endsWith("/photo")) return route.fulfill({ body: photo, contentType: "image/webp" });
    if (path.endsWith("/card-views")) {
      team.looks++;
      return route.fulfill({ body: photo, contentType: "image/webp" });
    }
    if (request.method() === "POST") {
      team.sent.push(request.postDataJSON());
      team.rows = team.rows.filter(({ user_id }) => !path.includes(user_id));
      return route.fulfill({ status: 204 });
    }
    team.reads++;
    return route.fulfill({
      json: {
        data: {
          ...rowOf(ana, "Ana Exemplo"),
          version: 7,
          professional_name: "Ana Corretora Exemplo",
          document: { type: "cpf", ending: "12" },
          has_photo: true,
          next_check_on: "2027-06-25",
          same_number: true,
          was_refused_or_suspended: false,
          same_document_refused: false,
          can_be_suspended: true,
          is_card_opened: team.looks > 0,
          history: [{ ...asked, event: "asked" }],
        },
      },
    });
  });
  return team;
}

const title = (page: Page, name: string) => page.getByRole("heading", { level: 1, name });
const card = (page: Page) => page.getByRole("img", { name: "Carteira enviada por Ana Exemplo" });

async function enter(page: Page, code = "123456") {
  await page.getByLabel("Senha", { exact: true }).fill("senhalonga1!");
  await page.getByRole("textbox", { name: "Código do aplicativo" }).fill(code);
  await page.keyboard.press("Enter");
}

for (const [who, access] of [["signed out", undefined], ["signed in, out of the team", "de-fora"]] as const) {
  test(`${who}: the area is the page of an address that does not exist`, async ({ page, context }) => {
    if (access) await signInAs(context, access);
    else {
      await context.route("**/api/me", (route) => refuse(route, 401, "unauthorized"));
      await context.route("**/api/sessions/refresh", (route) => refuse(route, 401, "unauthorized"));
    }
    const files: Promise<string>[] = [];
    page.on("response", (response) => {
      if (/\.js(\?|$)/.test(response.url())) files.push(response.text().catch(() => ""));
    });
    const visit = async (path: string) => {
      const answer = await page.goto(path);
      await expect(title(page, "Página não encontrada")).toBeVisible();
      await page.waitForLoadState("networkidle");
      const seen = { status: answer?.status(), tab: await page.title(), screen: await page.locator("body").ariaSnapshot() };
      return { seen, text: (await answer?.text()) ?? "" };
    };
    const unknown = (await visit("/nada-aqui")).seen;
    expect(unknown.status).toBe(404);
    for (const path of ["/equipe", "/equipe/creci", casePath, "/equipe/nada-aqui"]) {
      const { seen, text } = await visit(path);
      expect(seen, path).toEqual(unknown);
      expect(text, path).not.toMatch(/Área da equipe|Conferência/);
    }
    expect((await Promise.all(files)).filter((file) => /creci-checks|Área da equipe/.test(file))).toEqual([]);
  });
}

for (const [who, access] of Object.entries({
  "signed out": undefined,
  "signed in, out of the team or with the switch off": "de-fora",
  "with an error of the API": "com-erro",
  "with a slow API": "lenta",
})) {
  test(`${who}: status, headers and source are the ones of an address that does not exist`, async ({ request }) => {
    const cookie = access && `__Host-access=${access}`;
    for (const rest of ["", "/creci", `/creci/${ana}`, "/creci/%E0%A4%A", "/nada-aqui"]) {
      const area = await answerTo(request, `/equipe${rest}`, { asked: "equipe", cookie });
      expect(area, rest).toEqual(await answerTo(request, `/ninguem${rest}`, { asked: "ninguem", cookie }));
      expect(area.status).toBe(404);
      expect(area.text).toContain("Página não encontrada");
      const source = await (await request.get(`/equipe${rest}`, { headers: cookie ? { Cookie: cookie } : {} })).text();
      expect(source, rest).not.toMatch(/\(platform\)|_unknown|x-outsider|__next_error__/);
    }
  });
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`enters, compares and approves with the keyboard at ${width}px ${colorScheme}`, async ({ page, context }) => {
      const team = await openTeam(context);
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto("/equipe");
      await expect(page).toHaveURL("/equipe/creci");
      await expect(page).toHaveTitle("CRECI · Área da equipe");
      await expect(title(page, "Área da equipe")).toBeVisible();
      await expectAccessible(page, width);
      await enter(page, "000000");
      await expect(page.getByText("Código incorreto ou já usado. Espere o próximo código do aplicativo.")).toBeVisible();
      await expectAccessible(page, width);
      await enter(page);
      await expect(title(page, "CRECI")).toBeFocused();
      await expect(page.getByRole("navigation", { name: "Principal" })).toHaveCount(0);

      const row = page.getByRole("link", { name: new RegExp(`^Ana Exemplo CRECI-GO ${number} · Pessoa física Pediu em 26/12/2026`) });
      await expect(row).toBeVisible();
      await expectAccessible(page, width);
      await row.press("Enter");
      await expect(page).toHaveURL(casePath);
      await expect(title(page, "Ana Exemplo")).toBeFocused();
      await expect(page).toHaveTitle("Conferência · Área da equipe");
      await expect(page.getByRole("img", { name: "Foto do perfil de Ana Exemplo" })).toBeVisible();
      await expectAccessible(page, width);

      await page.getByRole("button", { name: "Aprovar", exact: true }).press("Enter");
      await expect(page.getByText("Abra a foto da carteira antes de aprovar.")).toBeVisible();
      await page.keyboard.press("Escape");
      await page.getByRole("button", { name: "Abrir a foto da carteira" }).press("Enter");
      await expect(card(page)).toBeFocused();
      expect(team.looks).toBe(1);
      await page.getByRole("button", { name: "Ampliar" }).press("Enter");
      await expect(page.getByRole("dialog", { name: "Foto da carteira" })).toBeVisible();
      await expectAccessible(page, width);
      await page.keyboard.press("Escape");

      await page.getByRole("button", { name: "Aprovar", exact: true }).press("Enter");
      const sheet = page.getByRole("dialog", { name: "Aprovar" });
      await sheet.getByRole("radio", { name: "Consulta no site do conselho" }).press("Space");
      for (const box of await sheet.getByRole("checkbox").all()) await box.press("Space");
      await expectAccessible(page, width);
      await sheet.getByRole("button", { name: "Aprovar conferência" }).press("Enter");
      await expect(page.getByText("Conferência aprovada.")).toBeVisible();
      await expect(page).toHaveURL("/equipe/creci");
      await expect(page.getByRole("link", { name: /^Bia Exemplo/ })).toBeFocused();
      await expect(page.getByRole("link", { name: /^Ana Exemplo/ })).toHaveCount(0);
      expect(team.sent).toEqual([
        {
          source: "council_search",
          confirms_registration: true,
          confirms_name: true,
          confirms_active: true,
          confirms_card: true,
          version: 7,
          same_number: true,
        },
      ]);
    });
  }
}

test("the end of the entry takes the photos away, and gives back what was being written", async ({ page, context }) => {
  const team = await openTeam(context, { isInside: true });
  await page.goto(casePath);
  await page.getByRole("button", { name: "Abrir a foto da carteira" }).click();
  await expect(card(page)).toBeVisible();
  const address = await card(page).getAttribute("src");
  expect(address).toMatch(/^blob:/);

  await page.getByRole("button", { name: "Recusar" }).click();
  await page.getByRole("radio", { name: "Outro motivo" }).click();
  await page.getByLabel("Explique para o corretor").fill("Falta a frente da carteira.");
  team.isInside = false;
  await page.getByRole("button", { name: "Recusar pedido" }).click();
  await expect(page.getByText("Sua entrada terminou. Confirme que é você para continuar.")).toBeVisible();
  await expect(page.getByRole("img")).toHaveCount(0);
  await expect(page.locator("body")).not.toContainText("Ana Exemplo");
  const isKept = (blob: string) =>
    new Promise<boolean>((resolve) => {
      const image = new Image();
      image.onload = () => resolve(true);
      image.onerror = () => resolve(false);
      image.src = blob;
    });
  expect(await page.evaluate(isKept, address!)).toBe(false);

  await enter(page);
  await expect(page.getByLabel("Explique para o corretor")).toHaveValue("Falta a frente da carteira.");
  await expect(card(page)).toHaveCount(0);
  await page.getByRole("button", { name: "Recusar pedido" }).click();
  await expect(page.getByText("Pedido recusado.")).toBeVisible();
  expect(team.sent).toEqual([{ reason: "other", message: "Falta a frente da carteira.", version: 7 }]);
});

test("nothing that was read stays in the browser, and leaving the area forgets it", async ({ page, context }) => {
  const team = await openTeam(context, { isInside: true });
  const accounts: (string | undefined)[] = [];
  context.on("request", (request) => {
    if (request.url().includes("/api/platform/")) accounts.push(request.headers()["x-workspace-id"]);
  });
  const kept = () =>
    page.evaluate(async () => JSON.stringify([location.href, history.state, { ...localStorage }, { ...sessionStorage }, await caches.keys(), document.title]));
  await page.goto("/equipe/creci?lista=buscar");
  await page.getByLabel("Estado (UF)").selectOption("GO");
  await page.getByLabel("Número do CRECI").fill(number);
  await page.getByRole("button", { name: "Buscar" }).click();
  await expect(page.getByText("Nenhuma inscrição decidida com este número neste estado.")).toBeVisible();
  expect(await kept()).not.toContain(number);

  await page.goto(casePath);
  await page.getByRole("button", { name: "Abrir a foto da carteira" }).click();
  await expect(card(page)).toBeVisible();
  expect(await kept()).not.toMatch(/Ana Exemplo|98765|blob:/);
  expect(new Set(accounts)).toEqual(new Set([undefined]));

  await page.getByRole("link", { name: "Voltar ao Imobflix" }).click();
  await expect(page).toHaveURL("/");
  await expect(page.getByRole("navigation", { name: "Principal" }).first()).toBeAttached();
  await expect(page.getByRole("link", { name: /equipe/i })).toHaveCount(0);
  const readsBefore = team.reads;
  await page.goBack();
  await expect(title(page, "Ana Exemplo")).toBeVisible();
  await expect(card(page)).toHaveCount(0);
  expect(team.reads).toBeGreaterThan(readsBefore);
});

test("signing out in another tab takes the data off this one", async ({ page, context }) => {
  await openTeam(context, { isInside: true });
  await context.route("**/api/sign-out", async (route) => {
    await context.clearCookies({ name: "__Host-access" });
    return route.fulfill({ status: 204 });
  });
  await page.goto(casePath);
  await page.getByRole("button", { name: "Abrir a foto da carteira" }).click();
  await expect(card(page)).toBeVisible();
  const other = await context.newPage();
  await other.goto("/equipe/creci");
  await other.getByRole("button", { name: "Sair" }).click();
  await expect(title(page, "Página não encontrada")).toBeVisible();
  await expect(page.locator("body")).not.toContainText("Ana Exemplo");
  await expect(page.getByRole("img", { name: /Ana Exemplo/ })).toHaveCount(0);
});

test("an access that is over is renewed inside the area, without losing the place", async ({ page, context }) => {
  await openTeam(context, { isInside: true });
  await page.goto("/equipe/creci");
  const row = page.getByRole("link", { name: /^Ana Exemplo/ });
  await expect(row).toBeVisible();
  await context.clearCookies({ name: "__Host-access" });
  let renewals = 0;
  await context.route("**/api/me", async (route) => {
    if (renewals === 0) return refuse(route, 401, "unauthorized");
    return route.fulfill({ json: { data: owner } });
  });
  await context.route("**/api/sessions/refresh", async (route) => {
    renewals++;
    await signInAs(context, "da-equipe");
    return route.fulfill({ status: 204 });
  });
  await row.click();
  await expect(title(page, "Ana Exemplo")).toBeVisible();
  expect(renewals).toBe(1);
});

test("nothing is lost with the text at 200%", async ({ page, context }) => {
  const team = await openTeam(context);
  await largeText(page);
  await page.goto("/equipe/creci");
  await expect(title(page, "Área da equipe")).toBeVisible();
  await expectNothingLost(page, page.getByRole("button", { name: "Entrar na área" }));
  team.isInside = true;
  await page.reload();
  await expect(page.getByRole("link", { name: /^Ana Exemplo/ })).toBeVisible();
  await expectNothingLost(page);
  await page.goto(casePath);
  await expect(title(page, "Ana Exemplo")).toBeVisible();
  await expectNothingLost(page);
  await page.getByRole("button", { name: "Suspender" }).click();
  await page.getByRole("radio", { name: "Outro motivo" }).click();
  await expectNothingLost(page, page.getByRole("button", { name: "Suspender conferência" }));
});
