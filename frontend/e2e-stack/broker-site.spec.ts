import { randomUUID } from "node:crypto";
import type { BrowserContext, Page } from "@playwright/test";
import { answerTo } from "../e2e/answer-to";
import { fillProfile, registerAuthorized } from "./broker";
import { photosOf } from "./files";
import { webUrl, withCheckedSites, withSite } from "./stack";
import { call, expect, get, heading, joinTeam, newPhone, send, shownAccount, signUpOwner, test, type Schemas } from "./test";

type MySite = Schemas["MySiteDto"];

test.describe.configure({ timeout: 240_000 });

const consent = "Autorizo Ana Exemplo a me responder sobre imóveis.";

/** Asks one of the servers that started for the test, which must accept it. */
const askAt = (context: BrowserContext, url: string) => async <Data>(method: string, path: string, data?: object) => {
  const headers = { Origin: url, ...(await shownAccount(context)) };
  const response = await context.request.fetch(`${url}/api${path}`, { method, data, headers });
  expect(response.ok(), `${method} ${path} ${response.status()}`).toBe(true);
  const isJson = response.headers()["content-type"]?.includes("json");
  return (isJson ? ((await response.json()) as { data: Data }).data : undefined) as Data;
};

/** As a link inside the app: no page of it has one to a site in the same tab. */
const pushTo = (page: Page, path: string) =>
  page.evaluate((to) => (window as unknown as { next: { router: { push(path: string): void } } }).next.router.push(to), path);

/** Everything of a site but turning it on. */
async function prepareSite(ask: ReturnType<typeof askAt>, address: string, property: { id: string; photoId: string }) {
  await ask("PUT", "/site/address", { address, version: (await ask<MySite>("GET", "/site")).version });
  await ask("PUT", "/site/form", { version: 0, is_active: true, consent_text: consent, policy_url: null });
  const { source_hash, version } = await ask<{ source_hash: string; version: number }>("GET", `/site/listings/${property.id}`);
  await ask("PUT", `/site/listings/${property.id}`, {
    source_hash, version, title: "Casa inventada com quintal", description: "Uma casa para este teste.", photos: [{ photo_id: property.photoId }], is_checked: true,
  });
}

test("a site opens with the real API, shows a property, takes a request for contact and closes at once", async ({ context, newContext }) => {
  const ana = await signUpOwner(context, "Ana");
  const [photo] = await photosOf(context, "teal");
  await fillProfile(context, ana.cpf, photo.buffer);
  const property = await registerAuthorized(context, photo.buffer);
  const account = (await shownAccount(context))["X-Workspace-Id"];
  const address = `ana-${account.slice(-12)}`;
  const outsider = await newContext();
  await signUpOwner(outsider, "Bia");

  await withSite(account, async (url) => {
    const ask = askAt(context, url);
    const mine = () => ask<MySite>("GET", "/site");
    const turn = async (is_on: boolean) => ask<MySite>("PUT", "/site/state", { is_on, version: (await mine()).version });

    const visitor = await newContext();
    const page = await visitor.newPage();
    const statusOf = async (path: string) => (await page.goto(`${url}/corretor/${path}`))!.status();

    await test.step("a broker out of the list has no menu, no page and no route", async () => {
      const bia = await outsider.newPage();
      await bia.goto(`${url}/meu-site`);
      await expect(heading(bia, "Página não encontrada")).toBeVisible();
      await expect(bia.getByRole("link", { name: "Imóveis", exact: true }).first()).toBeVisible();
      await expect(bia.getByRole("link", { name: "Meu site", exact: true })).toHaveCount(0);
      const headers = { Origin: url, ...(await shownAccount(outsider)) };
      for (const [method, path] of [["GET", ""], ["GET", "/form"], ["GET", "/listings"], ["GET", "/templates"], ["PUT", "/address"]]) {
        const data = method === "PUT" ? { address: `bia-${account.slice(-12)}`, version: 0 } : undefined;
        const answer = await outsider.request.fetch(`${url}/api/site${path}`, { method, data, headers });
        expect(answer.status(), `${method} /site${path}`).toBe(404);
      }
    });

    await test.step("off, it is as one that never existed", async () => {
      await prepareSite(ask, address, property);
      expect(await statusOf(address)).toBe(404);
      const closed = await page.getByRole("main").innerText();
      expect(await statusOf("nunca-existiu-aqui")).toBe(404);
      expect(await page.getByRole("main").innerText()).toBe(closed);
    });

    await test.step("on, anybody sees the property, and nothing that is private", async () => {
      expect((await turn(true)).state).toBe("on");
      expect(await statusOf(address)).toBe(200);
      await expect(page.getByText("Ana Exemplo").first()).toBeVisible();
      expect(await statusOf(`${address}/imoveis`)).toBe(200);
      await page.getByRole("link", { name: /Casa inventada com quintal/ }).first().click();
      await expect(heading(page, "Casa inventada com quintal")).toBeVisible();
      await expect(page.getByText("R$ 450.000").first()).toBeVisible();
      const image = page.locator('img[src*="/api/public/site-photos/"]').first();
      await expect.poll(() => image.evaluate((shown: HTMLImageElement) => shown.naturalWidth)).toBeGreaterThan(0);
      const html = await page.content();
      for (const kept of ["Rua Escondida", "Nota Reservada", "Olga Reservada", "Rua Reservada", ana.cpf, ana.email]) {
        expect(html.includes(kept), kept).toBe(false);
      }
    });

    await test.step("a request for contact becomes a customer of the broker", async () => {
      const whatsapp = newPhone();
      await page.getByLabel("Nome", { exact: true }).fill("Vera Visitante");
      await page.getByLabel("WhatsApp com DDD").fill(whatsapp);
      await page.getByRole("checkbox", { name: consent }).check();
      await page.getByRole("button", { name: "Enviar", exact: true }).click();
      await expect(page.getByRole("heading", { name: "Recebemos seus dados." })).toBeFocused();
      const found = async () => (await get<Schemas["ContactSummaryDto"][]>(context, "/contacts?text=Vera")).map(({ name }) => name);
      await expect.poll(found).toEqual(["Vera Visitante"]);
    });

    await test.step("off again, every page of it is gone at once", async () => {
      const images = await page.locator('img[src*="/api/public/site-photos/"]').first().getAttribute("src");
      expect((await turn(false)).state).toBe("off");
      expect(await statusOf(address)).toBe(404);
      expect(await statusOf(`${address}/imoveis`)).toBe(404);
      expect((await context.request.get(new URL(images!, url).href)).status()).toBe(404);
    });

    await test.step("a missing site and one turned off open the same page from inside the app", async () => {
      const app = await context.newPage();
      await app.goto(`${url}/meu-site`);
      await expect(heading(app, "Meu site")).toBeVisible();
      for (const to of ["nunca-existiu-aqui", address]) {
        await pushTo(app, `/corretor/${to}`);
        await expect(heading(app, "Esta página não está disponível.")).toBeVisible();
        await app.goBack();
        await expect(heading(app, "Meu site")).toBeVisible();
      }
    });
  });
  // The API of the stack has the switch on and nobody in the list.
  expect((await call(context, "GET", "/site")).status).toBe(404);

  await test.step("behind Caddy, a missing site also opens from inside the app", async () => {
    const app = await context.newPage();
    await app.goto("/configuracoes/perfil");
    await expect(heading(app, "Perfil")).toBeVisible();
    await pushTo(app, "/corretor/nunca-existiu-aqui");
    await expect(heading(app, "Esta página não está disponível.")).toBeVisible();
    await app.goBack();
    await expect(heading(app, "Perfil")).toBeVisible();
  });
});

test("a site is on the air only while our team has the CRECI checked", async ({ context, newContext }) => {
  const ana = await signUpOwner(context, "Ana");
  const [photo, card] = await photosOf(context, "teal", "tomato");
  await fillProfile(context, ana.cpf, photo.buffer);
  await send(context, "PUT", "/profile/creci-card", card.buffer);
  const property = await registerAuthorized(context, photo.buffer);
  const account = (await shownAccount(context))["X-Workspace-Id"];
  const { id } = await get<Schemas["CurrentUserDto"]>(context, "/me");
  const address = `ana-${account.slice(-12)}`;
  const never = `nunca-${account.slice(-12)}`;
  const team = await newContext();
  const bruno = await joinTeam(team);
  const { request } = await newContext();

  await withCheckedSites(account, async (url) => {
    const ask = askAt(context, url);
    const decide = askAt(team, url);
    const caseUrl = `/platform/creci-checks/${id}`;
    const requestCheck = async () => {
      const { steps } = await ask<Schemas["ProfileDto"]>("GET", "/profile");
      const versionOf = (key: string) => steps.find((step) => step.step === key)!.version;
      await ask("POST", "/profile/creci-check-requests", {
        identification_version: versionOf("identification"), creci_version: versionOf("creci"), consent_version: 2,
      });
    };
    const approve = async () => {
      await decide("POST", `${caseUrl}/card-views`);
      const { version, same_number } = await decide<Schemas["CreciCaseDto"]>("GET", caseUrl);
      await decide("POST", `${caseUrl}/approval`, {
        version, same_number, source: "council_search",
        confirms_registration: true, confirms_name: true, confirms_active: true, confirms_card: true,
      });
    };
    const sendLead = async (to: string) => {
      const lead = {
        submission_id: randomUUID(), name: "Vera Visitante", whatsapp: newPhone(), consent: true, consent_version: 1,
        page_url: `${url}/corretor/${to}/contato`,
      };
      const response = await request.post(`${url}/api/public/sites/${to}/leads`, { data: lead, headers: { Origin: url } });
      return { status: response.status(), text: await response.text() };
    };
    const photoAt = async (address: string) => {
      const response = await request.get(address);
      return { status: response.status(), body: (await response.body()).toString("base64") };
    };
    const pageOf = (to: string, rest = "") => answerTo(request, `${url}/corretor/${to}${rest}`, { asked: to });
    const mine = () => ask<MySite>("GET", "/site");

    await decide("POST", "/platform/entries", { password: bruno.password, code: await bruno.nextCode() });
    await prepareSite(ask, address, property);
    expect((await mine()).missing).toEqual(["creci_check"]);
    await requestCheck();
    await approve();
    await ask("PUT", "/site/state", { is_on: true, version: (await mine()).version });

    const open = await pageOf(address, "/imoveis");
    expect(open.status).toBe(200);
    const path = /\/api\/public\/site-photos\/[\w-]+\/\d+/.exec(open.text)![0];
    const image = new URL(path, url).href;
    const noImage = image.replace(/site-photos\/[\w-]+/, `site-photos/${randomUUID()}`);
    expect((await photoAt(image)).status).toBe(200);

    await test.step("barred, everything answers as an address that never existed, and the broker is told", async () => {
      await decide("POST", `${caseUrl}/suspension`, { reason: "reported" });
      for (const rest of ["", "/imoveis"]) {
        const gone = await pageOf(address, rest);
        expect(gone.status, rest).toBe(404);
        expect(gone, rest).toEqual(await pageOf(never, rest));
      }
      const noPhoto = await photoAt(image);
      expect(noPhoto.status).toBe(404);
      expect(noPhoto).toEqual(await photoAt(noImage));
      const noLead = await sendLead(address);
      expect(noLead.status).toBe(404);
      expect(noLead).toEqual(await sendLead(never));
      const { state, missing } = await mine();
      expect({ state, missing }).toEqual({ state: "closed", missing: ["creci_check"] });
    });

    await test.step("a new request does not open it, and checked again it comes back by itself", async () => {
      await requestCheck();
      expect((await pageOf(address)).status).toBe(404);
      await approve();
      expect((await pageOf(address)).status).toBe(200);
      expect((await photoAt(image)).status).toBe(200);
      expect((await sendLead(address)).status).toBe(202);
    });
  });
});
