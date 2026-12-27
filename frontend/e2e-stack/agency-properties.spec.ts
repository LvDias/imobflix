import { randomUUID } from "node:crypto";
import type { BrowserContext, Page } from "@playwright/test";
import { businessDate, formatDay } from "../components/shared/business-date";
import { storeAgencyProperty, webUrl } from "./stack";
import { openAll } from "../e2e/record-rows";
import { button, call, expect, get, heading, joinAccount, newPhone, region, send, shownAccount, signUpAgency, test, type Schemas } from "./test";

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

/** Ana's agency, with two brokers. */
async function signUpTeam(ana: BrowserContext, newContext: () => Promise<BrowserContext>) {
  const [bruno, caio] = [await newContext(), await newContext()];
  await signUpAgency(ana, "Ana");
  const brunoName = (await joinAccount(ana, bruno, "Bruno", "broker")).name;
  const caioName = (await joinAccount(ana, caio, "Caio", "broker")).name;
  const members = await get<Schemas["MemberDto"][]>(ana, "/members?per_page=100");
  const idOf = (name: string) => members.find((member) => member.name === name)!.id;
  const workspace = (await get<Schemas["CurrentUserDto"]>(ana, "/me")).workspace!.id;
  return { bruno, caio, brunoName, caioName, idOf, workspace };
}

test("the owner of the agency, the captor and a colleague read the same property, each one what they may", async ({ context, newContext }) => {
  const { bruno, caio, brunoName, caioName, idOf, workspace } = await signUpTeam(context, newContext);
  const stranger = await newContext();
  await signUpAgency(stranger, "Olga");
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
    for (const by of [context, bruno, caio]) {
      expect((await read(by, `/properties/${agencys}/arrival`)).status, "none arrives in an agency").toBe(404);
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
      await openAll(page);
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
    // The same for every cause: it does not say that the property exists.
    await expect(
      ofCaio.getByText("Ele pode ter sido removido, ter saído da imobiliária com o corretor que captou ou não estar mais disponível para você."),
    ).toBeVisible();
    const answered = await toCaio();
    for (const secret of [...everything, ofBruno]) expect(answered).not.toContain(secret);
  });

  await test.step("the captor changes with the page open: it keeps only the overview, and says why", async () => {
    await button(ofAna, "Trocar captador").click();
    const form = ofAna.getByRole("dialog", { name: "Trocar captador" });
    await form.getByRole("radio", { name: caioName }).click();
    await expect(form.getByText(`${brunoName} deixa de ver, se não for titular ou administrador.`)).toBeVisible();
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(ofAna.getByText("Captador alterado.").first()).toBeVisible();
    await expect(form).toBeHidden();
    await expect(captation(ofAna)).toContainText(caioName);
    await expect(button(ofAna, "Trocar captador")).toBeFocused();
    await expect(region(ofAna, "Histórico")).toContainText("Captador alterado");
    // As in the browser: it starts at the document and bubbles to the window.
    await ofTheCaptor.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
    await expect(ofTheCaptor.getByText("Você não é mais o captador deste imóvel.")).toBeVisible();
    await expect(heading(ofTheCaptor, ofAgency)).toBeFocused();
    await expect(region(ofTheCaptor, "Localização")).toContainText(`fale com ${caioName}.`);
    const main = ofTheCaptor.getByRole("main");
    for (const secret of [owner.name, street, notes]) await expect(main).not.toContainText(secret);
    await openAll(ofTheCaptor);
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

test("the captor writes the owner, the authorization and the rental, the owner of the agency ends it, and a colleague writes nothing", async ({
  context,
  newContext,
}) => {
  const { bruno, caio, brunoName, idOf, workspace } = await signUpTeam(context, newContext);
  const [second, tenant] = ["Otávio Inventado", "Tomás Inventado"].map((name) => ({ name, whatsapp: newPhone() }));
  const register = (person: typeof owner) => send<Schemas["ContactDto"]>(bruno, "POST", "/contacts", { ...person, ownership: "me" });
  const [first, added] = [await register(owner), await register(second)];
  const id = storeAgencyProperty(workspace, 1, { belongs_to: "agency", captor: idOf(brunoName), owner: first.id, title: ofAgency, street, notes });
  const path = `/properties/${id}`;
  const property = () => get<Schemas["PropertyDto"]>(bruno, path);
  const owners = () => get<Schemas["PropertyOwnersDto"]>(bruno, `${path}/owners`);
  const authorizations = () => get<Schemas["PropertyAuthorizationDto"][]>(bruno, `${path}/authorizations`);
  const rentals = () => get<Schemas["PropertyRentalDto"][]>(bruno, `${path}/rentals`);
  // It is stored only for sale, and that has no rental.
  await send(bruno, "PATCH", path, { version: (await property()).version, purpose: "sale_and_rent", rent_cents: 250_000 });

  const page = await bruno.newPage();
  await page.goto(`/imoveis/${id}`);
  await openAll(page);
  const dialog = (on: Page, name: string) => on.getByRole("dialog", { name });
  const save = async (on: Page, name: string, submit: string, message: string) => {
    await dialog(on, name).getByRole("button", { name: submit, exact: true }).click();
    await expect(on.getByText(message).first()).toBeVisible();
    await expect(dialog(on, name)).toBeHidden();
  };

  await test.step("the captor adds another owner, a customer of their own", async () => {
    const section = region(page, "Proprietários");
    await section.getByRole("button", { name: "Adicionar proprietário" }).click();
    const form = dialog(page, "Adicionar proprietário");
    await form.getByLabel("Buscar cliente").fill(second.name);
    await form.getByRole("list", { name: "Clientes encontrados" }).getByRole("button", { name: second.name }).click();
    await save(page, "Adicionar proprietário", "Salvar", "Proprietário adicionado.");
    await expect(section.getByRole("link", { name: second.name, exact: true })).toBeVisible();
    expect((await owners()).owners.map(({ contact_id }) => contact_id).sort()).toEqual([first.id, added.id].sort());
  });

  await test.step("registers the authorization, signed by both", async () => {
    const section = region(page, "Autorização para anunciar");
    await section.getByRole("button", { name: "Registrar autorização" }).click();
    const form = dialog(page, "Registrar autorização");
    for (const { name } of [owner, second]) await form.getByRole("checkbox", { name }).check();
    await form.getByLabel("A quem foi dada").fill("Imobiliária Inventada");
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByRole("radio", { name: "Venda e locação" }).click();
    await form.getByLabel("Início").fill(businessDate());
    await form.getByRole("radio", { name: "Prazo indeterminado" }).click();
    await form.getByRole("radio", { name: "Não", exact: true }).click();
    await save(page, "Registrar autorização", "Salvar", "Autorização registrada.");
    // Above the list, one more line for each purpose says the same.
    const registered = section.getByRole("listitem").filter({ has: page.getByRole("heading", { name: "Venda e locação" }) });
    await expect(registered.getByText("Em vigor", { exact: true })).toBeVisible();
    expect((await authorizations()).map(({ signers }) => signers.length)).toEqual([2]);
  });

  const rental = region(page, "Locação");
  await test.step("registers the rental, with a tenant who was not in Clientes", async () => {
    await rental.getByRole("button", { name: "Registrar locação" }).click();
    const form = dialog(page, "Registrar locação");
    await form.getByRole("radio", { name: "Residencial" }).click();
    await form.getByLabel("Início").fill(businessDate(-30));
    await form.getByRole("radio", { name: "Sem prazo" }).click();
    await form.getByRole("button", { name: "Continuar" }).click();
    for (const { name } of [owner, second]) await form.getByRole("checkbox", { name }).check();
    await form.getByLabel("Buscar cliente").fill(tenant.name);
    await form.getByRole("button", { name: "Cadastrar novo cliente" }).click();
    await form.getByLabel("WhatsApp", { exact: true }).fill(tenant.whatsapp);
    await form.getByRole("radio", { name: "Eu trouxe" }).click();
    await form.getByRole("button", { name: "Cadastrar e incluir" }).click();
    await expect(form.getByRole("button", { name: new RegExp(`^Tirar.*${tenant.name}$`) })).toBeVisible();
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByLabel("Dia do vencimento").fill("10");
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByRole("radio", { name: "Não", exact: true }).click();
    await save(page, "Registrar locação", "Registrar locação", "Locação registrada.");
    await expect(rental.getByRole("link", { name: tenant.name })).toBeVisible();
    expect((await property()).status).toBe("rented");
  });

  await test.step("corrects the rental", async () => {
    await rental.getByRole("button", { name: /^Mais ações da locação/ }).click();
    await rental.getByRole("button", { name: /^Corrigir/ }).click();
    await dialog(page, "Corrigir locação").getByRole("button", { name: /^Valores/ }).click();
    await dialog(page, "Corrigir locação").getByLabel("Dia do vencimento").fill("15");
    await save(page, "Corrigir locação", "Salvar correção", "Locação corrigida.");
    expect((await rentals())[0]).toMatchObject({ due_day: 15, rent_cents: 250_000 });
  });

  const ofCaio = await caio.newPage();
  const toCaio = answersTo(ofCaio);
  const people = [owner, second, tenant].flatMap(({ name, whatsapp }) => [name, whatsapp]);

  await test.step("a colleague reads only the overview, and the API refuses each of these writes", async () => {
    await ofCaio.goto(`/imoveis/${id}`);
    await expect(heading(ofCaio, ofAgency)).toBeVisible();
    await expect(region(ofCaio, "Localização")).toContainText(`fale com ${brunoName}.`);
    await expect(region(ofCaio, "Proprietários")).toHaveCount(0);
    await openAll(ofCaio);
    await expect(ofCaio.getByRole("button", { name: /^(Adicionar proprietário|Registrar|Corrigir|Encerrar|Reajustar)/ })).toHaveCount(0);

    // What the captor could send now, so that only who asks is wrong.
    const before = [await property(), await owners(), await authorizations(), await rentals()] as const;
    const [{ version }, , [authorization], [current]] = before;
    const signed: Schemas["PropertyAuthorizationTerms"] = {
      signer_ids: [first.id], given_to: "Outra", purpose: "sale", starts_on: businessDate(), has_no_end: true, is_exclusive: false,
    };
    const terms: Schemas["PropertyRentalTerms"] = {
      kind: "residential", starts_on: current.starts_on, has_no_end: true, landlord_ids: [first.id],
      tenant_ids: current.tenants.map(({ contact_id }) => contact_id!), rent_cents: 100, due_day: 1,
    };
    const ofRental = `${path}/rentals/${current.id}`;
    const ofAuthorization = `${path}/authorizations/${authorization.id}`;
    const writes: [string, string, unknown?][] = [
      ["PUT", `${path}/owners`, { version, contact_ids: [first.id] }],
      ["PUT", ofAuthorization, { version: authorization.version, terms: signed }],
      ["POST", `${ofAuthorization}/ending`, { version: authorization.version, last_day: businessDate() }],
      ["POST", `${path}/rentals?action_id=${randomUUID()}`, { property_version: version, terms }],
      ["PUT", ofRental, { version: current.version, terms }],
      ["POST", `${ofRental}/ending`, { version: current.version, ended_on: businessDate() }],
      ["DELETE", `${ofRental}?version=${current.version}`],
    ];
    for (const [method, to, body] of writes) expect([403, 404], `${method} ${to}`).toContain((await call(caio, method, to, body)).status);
    const registering = await caio.request.post(`${webUrl}/api${path}/authorizations?action_id=${randomUUID()}`, {
      headers: { Origin: webUrl, ...(await shownAccount(caio)) },
      multipart: { terms: JSON.stringify(signed) },
    });
    expect([403, 404]).toContain(registering.status());
    expect([await property(), await owners(), await authorizations(), await rentals()]).toEqual(before);
  });

  await test.step("the owner of the agency ends the rental", async () => {
    const ofAna = await context.newPage();
    await ofAna.goto(`/imoveis/${id}`);
    await openAll(ofAna);
    const section = region(ofAna, "Locação");
    await expect(section).toContainText(tenant.name);
    await section.getByRole("button", { name: /^Mais ações da locação/ }).click();
    await section.getByRole("button", { name: /^Encerrar/ }).click();
    await dialog(ofAna, "Encerrar locação").getByLabel("Data do encerramento").fill(businessDate());
    await save(ofAna, "Encerrar locação", "Encerrar locação", "Locação encerrada");
    await expect(section.getByText(`Locação encerrada em ${formatDay(businessDate())}.`)).toBeVisible();
    expect((await rentals())[0].state).toBe("ended");
    expect((await property()).status).toBe("off_market");
  });

  await test.step("the colleague still reads only the overview", async () => {
    await ofCaio.reload();
    await expect(heading(ofCaio, ofAgency)).toBeVisible();
    await expect(region(ofCaio, "Localização")).toContainText(`fale com ${brunoName}.`);
    for (const part of ["", "/owners", "/authorizations", "/rentals"]) expect((await read(caio, `${path}${part}`)).status, part).toBe(404);
    const answered = await toCaio();
    for (const secret of [...people, street, notes]) expect(answered).not.toContain(secret);
  });
});
