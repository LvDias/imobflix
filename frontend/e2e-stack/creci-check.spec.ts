import { randomInt } from "node:crypto";
import type { APIRequestContext, BrowserContext, Page } from "@playwright/test";
import { answerTo } from "../e2e/answer-to";
import openapi from "../openapi.json" with { type: "json" };
import { photosOf } from "./files";
import { changeTeam, openAt, takeMail, webUrl, withCreciReview } from "./stack";
import { button, call, expect, get, heading, joinTeam, send, shownAccount, signUpOwner, test, type Schemas } from "./test";

// Two servers start, and the application gives another code only every 30 seconds.
test.describe.configure({ timeout: 360_000 });

const stepPath = "/configuracoes/perfil?etapa=creci";
const fullName = "Ana Inventada";
const written = "Falta a frente da carteira nesta foto.";

/** Everything that a request needs, but the photo of the card. */
async function fillProfile(context: BrowserContext, cpf: string, number: string, photo: Buffer) {
  const save = (step: string, data: object) => send(context, "PUT", `/profile/${step}`, { version: 0, ...data });
  await save("identification", { full_name: fullName, professional_name: "Ana Exemplo", document: { type: "cpf", value: cpf } });
  await save("creci", { number, state: "GO", type: "individual", status: "active" });
  await send(context, "PUT", "/profile/photo", photo);
}

async function expectPhoto(page: Page, name: string) {
  const image = page.getByRole("img", { name });
  await expect(image).toBeVisible();
  await expect.poll(() => image.evaluate((shown: HTMLImageElement) => shown.naturalWidth)).toBeGreaterThan(0);
}

/** Every route of the area in the contract, about this person. */
const routesOfTheArea = (userId: string) =>
  Object.entries(openapi.paths).flatMap(([template, methods]) =>
    template.startsWith("/api/platform/")
      ? Object.keys(methods).map((method) => [method.toUpperCase(), template.replace("/api", "").replace("{user_id}", userId)])
      : [],
  );

/** The API and the pages answer as an address that does not exist. */
async function expectNoArea(request: APIRequestContext, apiUrl: string, siteUrl: string, userId: string) {
  const answer = async (method: string, path: string) => {
    const response = await request.fetch(`${apiUrl}${path}`, { method, headers: { Origin: webUrl } });
    const headers = Object.entries(response.headers()).filter(([name]) => name !== "date");
    return { status: response.status(), headers, text: await response.text() };
  };
  const routes = routesOfTheArea(userId);
  expect(routes).toHaveLength(10);
  for (const [method, path] of routes) {
    const unknown = await answer(method, "/nada-aqui");
    expect(unknown.status).toBe(404);
    expect(await answer(method, path), `${method} ${path}`).toEqual(unknown);
  }
  for (const rest of ["", "/creci", `/creci/${userId}`, "/creci/%E0%A4%A"]) {
    const area = await answerTo(request, `${siteUrl}/equipe${rest}`, { asked: "equipe" });
    expect(area.status, rest).toBe(404);
    expect(area, rest).toEqual(await answerTo(request, `${siteUrl}/nenhum${rest}`, { asked: "nenhum" }));
  }
}

test("our team checks a CRECI, and the broker follows it until the suspension; to anybody else the area does not exist", async ({
  page,
  context,
  newContext,
}) => {
  const ana = await signUpOwner(context, "Ana");
  const digits = String(randomInt(100_000, 1_000_000));
  const [portrait, card] = await photosOf(context, "teal", "tomato");
  await fillProfile(context, ana.cpf, `${digits}-F`, portrait.buffer);
  const { id } = await get<Schemas["CurrentUserDto"]>(context, "/me");
  const account = (await shownAccount(context))["X-Workspace-Id"];
  const team = await newContext();
  const bruno = await joinTeam(team);
  const stranger = await newContext();

  await withCreciReview(account, async (urls) => {
    const { apiUrl, siteUrl } = urls;
    // Only what the pages ask goes there: `context.request` keeps going to the common stack, which has the switch off.
    await openAt(context, urls);
    await openAt(team, urls);
    const area = await team.newPage();

    const ask = async (opener: string) => {
      await button(page, opener).click();
      const question = page.getByRole("alertdialog", { name: "Pedir a conferência do CRECI?" });
      await question.getByRole("button", { name: "Pedir conferência" }).click();
      await expect(page.getByText(/^Conferência pedida em /)).toBeVisible();
    };
    const openCase = async () => {
      await area.goto("/equipe/creci");
      await area.getByRole("link", { name: new RegExp(`^${fullName}, CRECI-GO ${digits}-`) }).click();
      await expect(heading(area, fullName)).toBeVisible();
    };
    /** Each decision is one e-mail, which only leads to the profile. */
    const readDecision = async () => {
      const mail = await takeMail(ana.email, "A conferência do seu CRECI terminou");
      expect(mail).toContain("etapa=creci");
      for (const kept of [fullName, digits, written]) expect(mail).not.toContain(kept);
      await page.goto(stepPath);
    };

    await test.step("signed out, or signed in out of the team, there is no area", async () => {
      await expectNoArea(stranger.request, apiUrl, siteUrl, id);
      await expectNoArea(context.request, apiUrl, siteUrl, id);
    });

    await test.step("the broker sends the photo of the card and asks", async () => {
      await page.goto(stepPath);
      await expect(page.getByText("CRECI ainda não conferido")).toBeVisible();
      await expect(button(page, "Pedir conferência")).toHaveCount(0);
      await page.getByRole("group", { name: "Foto da carteira" }).locator("input[type=file]").setInputFiles(card);
      await ask("Pedir conferência");
    });

    await test.step("somebody of the team enters with the password and the code", async () => {
      await area.goto("/equipe/creci");
      await expect(heading(area, "Área da equipe")).toBeVisible();
      expect((await team.request.get(`${apiUrl}/platform/creci-checks`)).status()).toBe(403);
      await area.getByLabel("Senha", { exact: true }).fill(bruno.password);
      await area.getByRole("textbox", { name: "Código do aplicativo" }).fill(await bruno.nextCode());
      await button(area, "Entrar na área").click();
      await expect(heading(area, "CRECI")).toBeVisible();
    });

    await test.step("compares, opens the card and approves", async () => {
      await openCase();
      await expect(area.getByRole("main")).toContainText(`${digits}-F`);
      await expect(area.getByRole("main")).not.toContainText(ana.cpf.replace(/\D/g, "").slice(0, 9));
      await expect(area.getByRole("link", { name: "Abrir a consulta do CRECI-GO" })).toHaveAttribute("href", /^https:/);
      await expectPhoto(area, `Foto do perfil de ${fullName}`);
      await button(area, "Aprovar").click();
      const sheet = area.getByRole("dialog", { name: "Aprovar" });
      await expect(sheet.getByText("Abra a foto da carteira antes de aprovar.")).toBeVisible();
      await area.keyboard.press("Escape");
      await expect(sheet).toBeHidden();
      await button(area, "Abrir a foto da carteira").click();
      await expectPhoto(area, `Carteira enviada por ${fullName}`);
      await button(area, "Aprovar").click();
      await sheet.getByRole("radio", { name: "Consulta no site do conselho" }).check();
      for (const box of await sheet.getByRole("checkbox").all()) await box.check();
      await sheet.getByRole("button", { name: "Aprovar conferência" }).click();
      await expect(area.getByText("Conferência aprovada.")).toBeVisible();
    });

    await test.step("the broker reads that it was checked, and that the card was opened, but not by whom", async () => {
      await readDecision();
      await expect(page.getByText(/^CRECI conferido em /)).toBeVisible();
      await button(page, /^Histórico da conferência/).click();
      await expect(page.getByText("A equipe do Imobflix abriu a foto da sua carteira")).toHaveCount(1);
      await expect(page.getByRole("main")).not.toContainText(bruno.name);
    });

    await test.step("another number ends the check at once, and the next request keeps it ended", async () => {
      await page.getByRole("textbox", { name: "Número do CRECI" }).fill(`${digits}-J`);
      await button(page, "Salvar e continuar").click();
      await page.getByRole("alertdialog", { name: "Mudar os dados conferidos?" }).getByRole("button", { name: "Mudar e salvar" }).click();
      await expect(heading(page, /^Etapa 3 de 6/, 2)).toBeVisible();
      await page.goto(stepPath);
      await expect(page.getByText("A conferência não vale mais")).toBeVisible();
      await ask("Pedir de novo");
      await expect(page.getByText(/está fora do ar até uma nova conferência aprovada/)).toBeVisible();
    });

    await test.step("the team refuses, and the broker reads the reason as it was written", async () => {
      await openCase();
      await button(area, "Recusar").click();
      const sheet = area.getByRole("dialog", { name: "Recusar" });
      await sheet.getByRole("radio", { name: "Outro motivo" }).check();
      await sheet.getByLabel("Explique para o corretor").fill(written);
      await sheet.getByRole("button", { name: "Recusar pedido" }).click();
      await expect(area.getByText("Pedido recusado.")).toBeVisible();
      await readDecision();
      await expect(page.getByText("Não conseguimos conferir")).toBeVisible();
      await expect(page.getByText(written).first()).toBeVisible();
    });

    await test.step("asks once more, and the team suspends", async () => {
      await ask("Pedir de novo");
      await openCase();
      await expect(area.getByText(/^Já recusamos ou suspendemos esta pessoa antes/)).toBeVisible();
      await button(area, "Suspender").click();
      const sheet = area.getByRole("dialog", { name: "Suspender" });
      const reason = "O conselho não mostra esta inscrição como ativa.";
      await sheet.getByRole("radio", { name: reason }).check();
      await sheet.getByRole("button", { name: "Suspender conferência" }).click();
      await expect(area.getByText("Conferência suspensa.")).toBeVisible();
      await readDecision();
      await expect(page.getByText(/^Conferência suspensa em /)).toBeVisible();
      await expect(page.getByText(reason).first()).toBeVisible();
    });

    await test.step("who leaves the team loses the area at the next request", async () => {
      expect((await team.request.get(`${apiUrl}/platform/creci-checks`)).status()).toBe(200);
      changeTeam("remove", bruno.email);
      await expectNoArea(team.request, apiUrl, siteUrl, id);
    });
  });
});

// On the common stack, behind Caddy, as in production.
test("with the switch off nobody has the area of the team, not even the team, and Caddy hides where Next sent the address", async ({
  context,
  newContext,
}) => {
  await signUpOwner(context, "Ana");
  const { id } = await get<Schemas["CurrentUserDto"]>(context, "/me");
  const team = await newContext();
  await joinTeam(team);
  await expectNoArea(team.request, `${webUrl}/api`, webUrl, id);
  for (const path of ["/equipe/creci", "/nenhum/creci"]) {
    const headers = (await team.request.get(webUrl + path, { headers: { RSC: "1" } })).headers();
    expect(Object.keys(headers).filter((name) => name.includes("rewritten")), path).toEqual([]);
  }
  const asNext = (first: string) => answerTo(team.request, `${webUrl}/${first}/creci`, { asked: first, RSC: "1" });
  const [hidden, unknown] = [await asNext("equipe"), await asNext("nenhum")];
  // The bodies are never equal: Next writes the id of each request in them.
  expect({ ...hidden, text: "" }).toEqual({ ...unknown, text: "" });
  for (const { text } of [hidden, unknown]) expect(text).not.toMatch(/\(platform\)|_unknown|x-outsider/);
  expect((await get<Schemas["ProfileDto"]>(context, "/profile")).creci_check ?? null).toBeNull();
  const body = { identification_version: 1, creci_version: 2, consent_version: 1 };
  expect((await call(context, "POST", "/profile/creci-check-requests", body)).status).toBe(404);
});
