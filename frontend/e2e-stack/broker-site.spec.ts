import { randomUUID } from "node:crypto";
import type { BrowserContext } from "@playwright/test";
import { answerTo } from "../e2e/answer-to";
import { photosOf } from "./files";
import { openAt, webUrl, withCheckedSites, withSite } from "./stack";
import { call, expect, get, heading, joinTeam, newPhone, send, shownAccount, signUpOwner, test, type Schemas } from "./test";

type Property = Schemas["PropertyDto"];
type Photo = Schemas["PropertyPhotoDto"];
type MySite = Schemas["MySiteDto"];

test.describe.configure({ timeout: 240_000 });

/** A complete profile, which a site needs. */
async function fillProfile(context: BrowserContext, cpf: string, photo: Buffer) {
  const save = (step: string, data: object) => send(context, "PUT", `/profile/${step}`, { version: 0, ...data });
  await save("identification", {
    full_name: "Ana Inventada",
    professional_name: "Ana Exemplo",
    document: { type: "cpf", value: cpf },
  });
  await save("creci", { number: "12345", state: "GO", type: "individual", status: "active" });
  await save("contact", {
    zip_code: "74000000", street: "Rua Reservada", number: "10", district: "Centro", city: "Goiânia", state: "GO", phones: [], social_links: [],
  });
  await save("service-area", { cities: ["Goiânia"], neighborhoods: [], specialties: [] });
  const sent = await context.request.put(`${webUrl}/api/profile/photo`, {
    data: photo,
    headers: { "Content-Type": "application/octet-stream", Origin: webUrl, ...(await shownAccount(context)) },
  });
  expect(sent.status(), await sent.text()).toBe(200);
}

/** A house with a photo and a signed authorization in force: what a site may show. */
async function registerAuthorized(context: BrowserContext, photo: Buffer) {
  const owner = await send<Schemas["ContactDto"]>(context, "POST", "/contacts", { name: "Olga Reservada", whatsapp: newPhone() });
  const { id, version } = await send<Property>(context, "POST", "/properties", {
    action_id: randomUUID(), purpose: "sale", category: "house", state: "GO", city: "Goiânia", district: "Setor Inventado",
    street: "Rua Escondida", number: "77", sale_price_cents: 45_000_000, private_notes: "Nota Reservada",
  });
  await send(context, "PUT", `/properties/${id}/owners`, { version, contact_ids: [owner.id] });
  await send(context, "POST", `/properties/${id}/photos?action_id=${randomUUID()}&batch_id=${randomUUID()}&place=1`, photo);
  const photos = () => get<Photo[]>(context, `/properties/${id}/photos`);
  await expect.poll(async () => (await photos())[0]?.status, { timeout: 60_000 }).toBe("ready");
  const terms = {
    purpose: "sale", signer_ids: [owner.id], given_to: "Ana Exemplo", is_exclusive: false, starts_on: "2026-01-02", has_no_end: true,
  };
  const signed = { name: "autorizacao.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.7 autorizacao inventada") };
  const registered = await context.request.post(`${webUrl}/api/properties/${id}/authorizations?action_id=${randomUUID()}`, {
    headers: { Origin: webUrl, ...(await shownAccount(context)) },
    multipart: { terms: JSON.stringify(terms), file: signed },
  });
  expect(registered.status(), await registered.text()).toBeLessThan(300);
  return { id, photoId: (await photos())[0].id };
}

const consent = "Autorizo Ana Exemplo a me responder sobre imóveis.";

/** Asks one of the servers that started for the test, which must accept it. */
const askAt = (context: BrowserContext, apiUrl: string) => async <Data>(method: string, path: string, data?: object) => {
  const headers = { Origin: webUrl, ...(await shownAccount(context)) };
  const response = await context.request.fetch(`${apiUrl}${path}`, { method, data, headers });
  expect(response.ok(), `${method} ${path} ${response.status()}`).toBe(true);
  const isJson = response.headers()["content-type"]?.includes("json");
  return (isJson ? ((await response.json()) as { data: Data }).data : undefined) as Data;
};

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

  await withSite(account, async ({ apiUrl, siteUrl }) => {
    const ask = askAt(context, apiUrl);
    const mine = () => ask<MySite>("GET", "/site");
    const turn = async (is_on: boolean) => ask<MySite>("PUT", "/site/state", { is_on, version: (await mine()).version });

    const visitor = await newContext();
    await openAt(visitor, { apiUrl, siteUrl });
    const page = await visitor.newPage();
    const statusOf = async (path: string) => (await page.goto(`${webUrl}/corretor/${path}`))!.status();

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
      expect((await context.request.get(new URL(images!, apiUrl).href)).status()).toBe(404);
    });
  });
  // The API of the stack has the switch off, as production.
  expect((await call(context, "GET", "/site")).status).toBe(404);

  await test.step("behind Caddy, a missing site also opens from inside the app", async () => {
    const app = await context.newPage();
    await app.goto("/configuracoes/perfil");
    await expect(heading(app, "Perfil")).toBeVisible();
    // No page of the app links to a site in the same tab.
    await app.evaluate(() => (window as unknown as { next: { router: { push(path: string): void } } }).next.router.push("/corretor/nunca-existiu-aqui"));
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

  await withCheckedSites(account, async ({ apiUrl, siteUrl }) => {
    const ask = askAt(context, apiUrl);
    const decide = askAt(team, apiUrl);
    const caseUrl = `/platform/creci-checks/${id}`;
    const requestCheck = async () => {
      const { steps } = await ask<Schemas["ProfileDto"]>("GET", "/profile");
      const versionOf = (key: string) => steps.find((step) => step.step === key)!.version;
      await ask("POST", "/profile/creci-check-requests", {
        identification_version: versionOf("identification"), creci_version: versionOf("creci"), consent_version: 1,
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
        page_url: `${webUrl}/corretor/${to}/contato`,
      };
      const response = await request.post(`${apiUrl}/public/sites/${to}/leads`, { data: lead, headers: { Origin: webUrl } });
      return { status: response.status(), text: await response.text() };
    };
    const photoAt = async (url: string) => {
      const response = await request.get(url);
      return { status: response.status(), body: (await response.body()).toString("base64") };
    };
    const pageOf = (to: string, rest = "") => answerTo(request, `${siteUrl}/corretor/${to}${rest}`, { asked: to });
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
    const image = new URL(path, apiUrl).href;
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
