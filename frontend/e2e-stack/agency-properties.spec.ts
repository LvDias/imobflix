import type { BrowserContext, Page } from "@playwright/test";
import { changeCaptor, storeAgencyProperty } from "./stack";
import { button, call, expect, get, heading, joinAccount, newPhone, region, send, signUpAgency, test, type Schemas } from "./test";

test.describe.configure({ timeout: 180_000 });

const owner = { name: "Olga Inventada", whatsapp: newPhone() };
const street = "Rua Inventada do Segredo";
const notes = "A chave fica com a vizinha.";
const everything = [owner.name, owner.whatsapp, street, notes];
const ofAgency = "Casa da imobiliária";
const ofBruno = "Casa do Bruno";

const read = async (by: BrowserContext, path: string) => {
  const { status, body } = await call(by, "GET", path);
  return { status, text: JSON.stringify(body) };
};
const titles = async (by: BrowserContext) =>
  (await get<Schemas["PropertySummaryDto"][]>(by, "/properties?status=all")).map(({ title }) => title).sort();

/** Everything that the API answers to this page, for what may never leave the server. */
function answersTo(page: Page) {
  const answers: Promise<string>[] = [];
  page.on("response", (response) => {
    if (response.url().includes("/api/")) answers.push(response.text().catch(() => ""));
  });
  return async () => (await Promise.all(answers)).join();
}

test("the owner of the agency, the captor and a colleague read the same property, each one what they may", async ({ context, newContext }) => {
  const [bruno, caio, stranger] = [await newContext(), await newContext(), await newContext()];
  await signUpAgency(context, "Ana");
  const brunoName = (await joinAccount(context, bruno, "Bruno", "broker")).name;
  const caioName = (await joinAccount(context, caio, "Caio", "broker")).name;
  await signUpAgency(stranger, "Olga");
  const members = await get<Schemas["MemberDto"][]>(context, "/members?per_page=100");
  const idOf = (name: string) => members.find((member) => member.name === name)!.id;
  const workspace = (await get<Schemas["CurrentUserDto"]>(context, "/me")).workspace!.id;
  const contact = await send<Schemas["ContactDto"]>(bruno, "POST", "/contacts", { ...owner, ownership: "me" });
  const store = (number: number, belongs_to: "agency" | "captor", title: string) =>
    storeAgencyProperty(workspace, number, { belongs_to, captor: idOf(brunoName), owner: contact.id, title, street, notes });
  const agencys = store(1, "agency", ofAgency);
  const brunos = store(2, "captor", ofBruno);

  await test.step("the API gives the team only the overview of the one of the agency", async () => {
    for (const by of [context, bruno]) {
      expect(await titles(by)).toEqual([ofAgency, ofBruno]);
      for (const id of [agencys, brunos]) {
        const record = await read(by, `/properties/${id}`);
        expect(record.status).toBe(200);
        for (const secret of [street, notes]) expect(record.text).toContain(secret);
        expect((await read(by, `/properties/${id}/owners`)).text).toContain(owner.name);
      }
    }
    expect(await titles(caio)).toEqual([ofAgency]);
    const overview = await read(caio, `/properties/${agencys}/overview`);
    expect(overview.status).toBe(200);
    expect(overview.text).toContain(brunoName);
    for (const secret of everything) expect(overview.text).not.toContain(secret);
    for (const part of ["", "/owners", "/registry-number", "/documents", "/history", "/price-changes", "/authorizations", "/rentals"]) {
      expect((await read(caio, `/properties/${agencys}${part}`)).status, part).toBe(404);
    }
    for (const part of ["", "/overview", "/owners"]) expect((await read(caio, `/properties/${brunos}${part}`)).status, part).toBe(404);
    for (const id of [agencys, brunos]) {
      for (const part of ["", "/overview"]) expect((await read(stranger, `/properties/${id}${part}`)).status, part).toBe(404);
    }
    expect(await titles(stranger)).toEqual([]);
  });

  const [ofAna, ofTheCaptor, ofCaio] = [await context.newPage(), await bruno.newPage(), await caio.newPage()];
  const toCaio = answersTo(ofCaio);
  const captation = (page: Page) => region(page, "Captação");

  await test.step("the owner of the agency and the captor see all of it", async () => {
    for (const page of [ofAna, ofTheCaptor]) {
      await page.goto(`/imoveis/${agencys}`);
      await expect(heading(page, ofAgency)).toBeVisible();
      await expect(region(page, "Localização")).toContainText(street);
      await expect(region(page, "Anotações internas")).toContainText(notes);
      await expect(region(page, "Proprietários")).toContainText(owner.name);
      await expect(button(page, "Editar Preços")).toBeVisible();
    }
    await expect(captation(ofAna)).toContainText(brunoName);
    await expect(captation(ofAna)).not.toContainText("(você)");
    await expect(captation(ofTheCaptor)).toContainText(`${brunoName} (você)`);
  });

  await test.step("the colleague gets there by the list, and is sent to the captor", async () => {
    await ofCaio.goto("/imoveis?situacao=todas");
    const list = ofCaio.getByRole("main");
    await expect(list.getByRole("link", { name: new RegExp(ofBruno) })).toHaveCount(0);
    await list.getByRole("link", { name: new RegExp(ofAgency) }).click();
    await expect(heading(ofCaio, ofAgency)).toBeVisible();
    await expect(region(ofCaio, "Localização")).toContainText(`fale com ${brunoName}.`);
    for (const name of ["Proprietários", "Anotações internas", "Arquivos", "Matrícula", "Histórico"]) await expect(region(ofCaio, name)).toHaveCount(0);
    await ofCaio.goto(`/imoveis/${brunos}`);
    await expect(heading(ofCaio, "Não encontramos este imóvel")).toBeVisible();
    const answered = await toCaio();
    for (const secret of [...everything, ofBruno]) expect(answered).not.toContain(secret);
  });

  await test.step("the captor changes with the page open: it keeps only the overview, and says why", async () => {
    changeCaptor(agencys, idOf(caioName));
    // As in the browser: it starts at the document and bubbles to the window.
    await ofTheCaptor.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
    await expect(ofTheCaptor.getByText("Você não é mais o captador deste imóvel.")).toBeVisible();
    await expect(heading(ofTheCaptor, ofAgency)).toBeFocused();
    await expect(region(ofTheCaptor, "Localização")).toContainText(`fale com ${caioName}.`);
    const main = ofTheCaptor.getByRole("main");
    for (const secret of [owner.name, street, notes]) await expect(main).not.toContainText(secret);
    await expect(ofTheCaptor.getByRole("button", { name: /^(Editar|Mudar situação|Remover imóvel)/ })).toHaveCount(0);
    expect((await read(bruno, `/properties/${agencys}`)).status).toBe(404);

    await ofCaio.goto(`/imoveis/${agencys}`);
    await expect(region(ofCaio, "Localização")).toContainText(street);
    await expect(captation(ofCaio)).toContainText(`${caioName} (você)`);
  });

  await test.step("the one of Bruno is still his", async () => {
    await ofTheCaptor.goto(`/imoveis/${brunos}`);
    await expect(captation(ofTheCaptor)).toContainText("Você, como captador");
    await expect(captation(ofTheCaptor)).toContainText("Você, o titular e os administradores");
    await expect(region(ofTheCaptor, "Localização")).toContainText(street);
  });
});
