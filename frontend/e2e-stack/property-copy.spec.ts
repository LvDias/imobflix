import { randomUUID } from "node:crypto";
import type { BrowserContext } from "@playwright/test";
import { businessDate } from "../components/shared/business-date";
import { address, photosOf } from "./files";
import { databaseDump, endRental, newCpf, propertyCopies, routinesUntil, webUrl } from "./stack";
import { openAll } from "../e2e/record-rows";
import { button, call, expect, get, heading, joinAccount, newPhone, region, send, shownAccount, signUpAgency, test, type Schemas } from "./test";

type Contact = Schemas["ContactDto"];
type Property = Schemas["PropertyDto"];
type Photo = Schemas["PropertyPhotoDto"];
type Rental = Schemas["PropertyRentalDto"];
type Authorization = Schemas["PropertyAuthorizationDto"];
type Request = Schemas["CustomerRequestDto"];
type Departure = Schemas["MyDepartureDto"];
type Customer = { id: string; name: string; whatsapp: string; cpf: string };
type File = { name: string; buffer: Buffer };

test.describe.configure({ timeout: 300_000 });
// A skipped case proves nothing, so a stack without them fails here.
test.beforeAll(() => {
  const off = ["AGENCY_PROPERTIES_ENABLED", "DEPARTURES_ENABLED", "DEPARTURE_PACKAGES_ENABLED"].filter((name) => process.env[name] !== "true");
  if (off.length > 0) throw new Error(`${off.join(" and ")} must be true here and in the stack, as \`make e2e-stack\` does`);
});

const today = businessDate();
const thisMonth = `${today.slice(0, 7)}-01`;
const pdf = (name: string): File => ({ name: `${name}.pdf`, buffer: Buffer.from(`%PDF-1.7 ${name}`) });

/** Ana's agency. Bruno, who will leave, and Caio are brokers. */
async function signUpTeam(ana: BrowserContext, newContext: () => Promise<BrowserContext>) {
  const [bruno, caio] = [await newContext(), await newContext()];
  const owner = await signUpAgency(ana, "Ana");
  const broker = await joinAccount(ana, bruno, "Bruno", "broker");
  const colleague = await joinAccount(ana, caio, "Caio", "broker");
  return { bruno, owner, broker, colleague };
}

/** A customer of the broker, who goes with them. */
async function register(by: BrowserContext, name: string): Promise<Customer> {
  const [whatsapp, cpf] = [newPhone(), newCpf()];
  const { id } = await send<Contact>(by, "POST", "/contacts", { name, whatsapp, ownership: "me", document: { type: "cpf", value: cpf } });
  return { id, name, whatsapp, cpf };
}

async function registerProperty(
  by: BrowserContext,
  title: string,
  owners: Customer[],
  more: Partial<Schemas["RegisterPropertyBody"]> = {},
) {
  const { id, version } = await send<Property>(by, "POST", "/properties", {
    action_id: randomUUID(),
    belongs_to: "captor",
    title,
    purpose: "sale_and_rent",
    category: "house",
    state: "GO",
    city: "Goiânia",
    district: "Setor Inventado",
    sale_price_cents: 50_000_000,
    rent_cents: 250_000,
    ...more,
  } satisfies Schemas["RegisterPropertyBody"]);
  if (owners.length > 0) await send(by, "PUT", `/properties/${id}/owners`, { version, contact_ids: owners.map((one) => one.id) });
  return id;
}

const photosIn = (by: BrowserContext, id: string) => get<Photo[]>(by, `/properties/${id}/photos`);

/** Ready before anybody leaves: one still in preparation comes in a later round. */
async function sendPhotos(by: BrowserContext, id: string, files: File[]) {
  const batch = randomUUID();
  for (const [index, { buffer }] of files.entries()) {
    await send(by, "POST", `/properties/${id}/photos?action_id=${randomUUID()}&batch_id=${batch}&place=${index + 1}`, buffer);
  }
  const ready = async () => (await photosIn(by, id)).filter(({ status }) => status === "ready").length;
  await expect.poll(ready, { timeout: 60_000 }).toBe(files.length);
}

async function sendFile(by: BrowserContext, path: string, { name, buffer }: File) {
  const response = await by.request.post(`${webUrl}/api${path}`, {
    headers: { Origin: webUrl, "X-File-Name": name, "Content-Type": "application/octet-stream", ...(await shownAccount(by)) },
    data: buffer,
  });
  expect(response.status(), await response.text()).toBe(201);
}

async function authorize(by: BrowserContext, property: string, signer: Customer, given_to: string, { name, buffer }: File) {
  const terms = { purpose: "sale", signer_ids: [signer.id], given_to, is_exclusive: false, starts_on: thisMonth, has_no_end: true };
  const response = await by.request.post(`${webUrl}/api/properties/${property}/authorizations?action_id=${randomUUID()}`, {
    headers: { Origin: webUrl, ...(await shownAccount(by)) },
    multipart: { terms: JSON.stringify(terms), file: { name, mimeType: "application/pdf", buffer } },
  });
  expect(response.status(), await response.text()).toBe(201);
}

async function rent(by: BrowserContext, property: string, landlord: Customer, tenant: Customer) {
  const { version: property_version } = await get<Property>(by, `/properties/${property}`);
  return send<Rental>(by, "POST", `/properties/${property}/rentals?action_id=${randomUUID()}`, {
    property_version,
    terms: {
      kind: "residential",
      starts_on: "2026-01-02",
      has_no_end: true,
      landlord_ids: [landlord.id],
      tenant_ids: [tenant.id],
      rent_cents: 250_000,
      due_day: 10,
    } satisfies Schemas["PropertyRentalTerms"],
  });
}

const end = (by: BrowserContext, property: string, { id, version }: Rental, ended_on: string) =>
  send(by, "POST", `/properties/${property}/rentals/${id}/ending`, { ended_on, reason: "Motivo inventado", version } satisfies Schemas["EndPropertyRentalBody"]);

async function leave(broker: BrowserContext, current_password: string) {
  const { version } = await get<Schemas["DeparturePreviewDto"]>(broker, "/departure-preview");
  return (await send<{ id: string }>(broker, "POST", "/member-departures/start", { version, current_password })).id;
}

async function bytesOf(by: BrowserContext, url: string) {
  const response = await by.request.get(url);
  expect(response.status()).toBe(200);
  return (await response.body()).toString("base64");
}

/** Each photo in its place, with what the storage gives for each of its sizes. */
const shownPhotos = async (by: BrowserContext, id: string) =>
  Promise.all(
    (await photosIn(by, id)).map(async ({ caption, is_cover, versions }) => ({
      caption,
      is_cover,
      sizes: await Promise.all(
        [...versions].sort((one, other) => one.width - other.width).map(async ({ width, height, url }) => ({ width, height, bytes: await bytesOf(by, url) })),
      ),
    })),
  );

const dataOf = ({ title, purpose, category, status, state, city, district, street, number, sale_price_cents, rent_cents, description }: Property) => ({
  title, purpose, category, status, state, city, district, street, number, sale_price_cents, rent_cents, description,
});

const namesIn = async (by: BrowserContext) => (await get<Contact[]>(by, "/contacts?per_page=100")).map(({ name }) => name).sort();
const propertiesIn = (by: BrowserContext) => get<Schemas["PropertySummaryDto"][]>(by, "/properties?status=all&per_page=100");
const ownersOf = async (by: BrowserContext, id: string) => (await get<Schemas["PropertyOwnersDto"]>(by, `/properties/${id}/owners`)).owners;

test("the property of who left arrives whole in the individual account, once, and nothing of the agency comes along", async ({
  context,
  newContext,
}) => {
  const { bruno, owner, broker, colleague } = await signUpTeam(context, newContext);
  const members = await get<Schemas["MemberDto"][]>(context, "/members?per_page=100");
  const agency = (await get<Schemas["CurrentUserDto"]>(context, "/me")).workspace!.id;
  const [rui, tiago, celia] = [await register(bruno, "Rui Inventado"), await register(bruno, "Tiago Inventado"), await register(bruno, "Célia Inventada")];
  const [deed, signed, contract] = [pdf("matricula-inventada"), pdf("autorizacao-inventada"), pdf("contrato-inventado")];
  const givenTo = "Corretora Inventada do Papel";
  const notes = "Anotação interna inventada";
  const oldRent = 231_700;
  const title = "Casa Inventada do Lago";

  // The one of the agency comes first, so that the code of the other changes when it arrives.
  const stays = await registerProperty(bruno, "Casa Inventada da Imobiliária", [], { belongs_to: "agency" });
  const goes = await registerProperty(bruno, title, [rui], {
    street: "Rua Inventada do Lago",
    number: "10",
    description: "Descrição inventada",
    private_notes: notes,
  });
  const path = `/properties/${goes}`;
  const version = async (by = bruno) => (await get<Property>(by, path)).version;

  await test.step("the broker fills the property, and the owner of the agency changes its rent", async () => {
    await send(bruno, "PATCH", path, { version: await version(), sale_price_cents: 48_000_000 });
    for (const rent_cents of [oldRent, 260_000]) await send(context, "PATCH", path, { version: await version(context), rent_cents });
    await sendPhotos(bruno, goes, await photosOf(bruno, "tomato", "teal", "gold"));
    const { data, meta } = (await call<Schemas["PropertyPhotoListResponse"]>(bruno, "GET", `${path}/photos`)).body;
    const [first, second, third] = data.map(({ id }) => id);
    await send(bruno, "PUT", `${path}/photos/order`, { photo_ids: [third, first, second], version: meta.version });
    await send(bruno, "PATCH", `${path}/photos/${third}`, { caption: "Fachada inventada" });
    await sendFile(bruno, `${path}/documents?kind=registry_record`, deed);
    await send(bruno, "PUT", `${path}/registry-number`, { registry_number: "123.456", version: await version() });
    await authorize(bruno, goes, rui, givenTo, signed);
    const rental = await rent(bruno, goes, rui, tiago);
    await sendFile(bruno, `${path}/rentals/${rental.id}/files?kind=contract`, contract);
    const [current] = await get<Rental[]>(bruno, `${path}/rentals`);
    await end(bruno, goes, current, today);
  });
  const rented = await registerProperty(bruno, "Casa Inventada Alugada", [celia]);
  const inForce = await rent(bruno, rented, celia, tiago);
  const before = { data: dataOf(await get<Property>(bruno, path)), photos: await shownPhotos(bruno, goes) };
  expect(before.photos.map(({ caption }) => caption ?? null)).toEqual(["Fachada inventada", null, null]);

  const departure = await leave(bruno, broker.password);
  const record = async () => (await call<{ data: Departure }>(bruno, "GET", `/departures/${departure}`)).body.data;
  const ofTheAgency = async () => [
    await propertiesIn(context),
    await get<Property>(context, `/properties/${stays}`),
    (await call(context, "GET", `/member-departures/${departure}`)).body,
    await get<Contact[]>(context, "/contacts?per_page=100"),
  ];
  const page = await bruno.newPage();
  const own = region(page, "Seus imóveis").getByRole("listitem");

  const readByTheAgency = await test.step("without an individual account it waits, and who left opens nothing of it", async () => {
    await routinesUntil(async () => propertyCopies(departure)[goes] === "waiting");
    expect(await record()).toMatchObject({ properties_arrived: 0 });
    for (const part of ["", "/overview", "/owners", "/photos", "/history"]) {
      expect([403, 404], part).toContain((await call(bruno, "GET", `${path}${part}`)).status);
    }
    await page.goto(`/configuracoes/seguranca/saidas/${departure}`);
    await expect(own).toHaveText(["IM-0002: ainda não chegou", "IM-0003: ainda não chegou"]);
    await expect(page.getByRole("main")).not.toContainText(title);
    const read = await ofTheAgency();
    expect(JSON.stringify(read)).toContain("Casa Inventada da Imobiliária");
    return read;
  });

  const arrived = await test.step("with the account, the customers arrive, then the property and its photos", async () => {
    await send(bruno, "POST", "/workspaces", { name: broker.account, document_type: "cpf", document: broker.cpf });
    await routinesUntil(async () => {
      const [property] = await propertiesIn(bruno);
      return Boolean(property) && (await photosIn(bruno, property.id)).length === 3;
    });
    const found = await propertiesIn(bruno);
    expect(found.map(({ title }) => title)).toEqual([title]);
    expect(found[0].id).not.toBe(goes);
    expect(await namesIn(bruno)).toEqual([celia.name, rui.name, tiago.name].sort());
    return found[0].id;
  });
  const there = `/properties/${arrived}`;

  await test.step("everything that is of the property is there, with the same bytes", async () => {
    const property = await get<Property>(bruno, there);
    expect(dataOf(property)).toEqual(before.data);
    expect(property).toMatchObject({ code: "IM-0001" });
    expect(property.private_notes ?? null).toBeNull();
    expect(property.listing ?? null).toBeNull();
    expect(await shownPhotos(bruno, arrived)).toEqual(before.photos);

    const [person] = await ownersOf(bruno, arrived);
    expect(person).toMatchObject({ name: rui.name, is_removed: false });
    expect(person.contact_id).not.toBe(rui.id);
    expect((await get<Contact>(bruno, `/contacts/${person.contact_id}`)).name).toBe(rui.name);
    expect((await send<{ value: string }>(bruno, "POST", `${there}/registry-number/reveals`)).value).toBe("123.456");

    const opens = async (file: string, { buffer }: File) => expect(await bytesOf(bruno, await address(bruno, `${there}${file}`))).toBe(buffer.toString("base64"));
    const [document] = await get<Schemas["PropertyDocumentDto"][]>(bruno, `${there}/documents`);
    expect(document).toMatchObject({ file_name: deed.name, kind: "registry_record" });
    await opens(`/documents/${document.id}`, deed);
    const [authorization] = await get<Authorization[]>(bruno, `${there}/authorizations`);
    // The one of the agency ended when the broker left.
    expect(authorization).toMatchObject({ given_to: givenTo, ended_on: today, signers: [{ name: rui.name }] });
    await opens(`/authorizations/${authorization.id}/file`, signed);
    const [rental] = await get<Rental[]>(bruno, `${there}/rentals`);
    expect(rental).toMatchObject({ rent_cents: 250_000, ending: { ended_on: today }, landlords: [{ name: rui.name }], tenants: [{ name: tiago.name }] });
    const [file] = await get<Schemas["PropertyRentalFileDto"][]>(bruno, `${there}/rentals/${rental.id}/files`);
    expect(file).toMatchObject({ file_name: contract.name, kind: "contract" });
    await opens(`/rentals/${rental.id}/files/${file.id}`, contract);
    expect(await get(bruno, `${there}/arrival`)).toMatchObject({
      authorization: "ended_with_departure", has_rental_without_party: false, missing_files_count: 0, reviewed_at: null,
    });
  });

  await test.step("the history has the prices of the broker, and nothing says who or what it was in the agency", async () => {
    const history = await get<Schemas["PropertyHistoryDto"][]>(bruno, `${there}/history?per_page=100`);
    expect(history[0].kind).toBe("arrived");
    expect(history.map(({ changed_by }) => changed_by ?? null)).toEqual(history.map(() => null));
    expect(history.map(({ price }) => price)).toContainEqual(expect.objectContaining({ from_cents: 50_000_000, to_cents: 48_000_000 }));
    const parts = ["", "/owners", "/photos", "/documents", "/authorizations", "/rentals", "/arrival", "/history?per_page=100"];
    const answers = JSON.stringify([
      await Promise.all(parts.map((part) => get(bruno, `${there}${part}`))),
      await propertiesIn(bruno),
    ]);
    const ofTheOrigin = [
      goes, stays, rented, agency, rui.id, tiago.id, celia.id, ...members.map(({ id }) => id),
      owner.name, owner.account, colleague.name, notes, String(oldRent),
    ];
    for (const secret of ofTheOrigin) expect(answers.includes(secret), secret).toBe(false);
  });

  await test.step("who left goes from the page of the departure to it, and checks it", async () => {
    await page.reload();
    await expect(own).toHaveText(["IM-0002: chegou como IM-0001", "IM-0003: ainda não chegou"]);
    await page.goto("/");
    const block = region(page, /^Imóveis que chegaram/);
    await block.getByRole("link", { name: "Ver imóveis" }).click();
    await expect(page).toHaveURL(`${webUrl}/imoveis?chegada=pendentes`);
    await page.getByRole("main").getByRole("link", { name: title }).filter({ visible: true }).first().click();
    await expect(heading(page, title)).toBeVisible();
    await openAll(page);
    const card = region(page, "Este imóvel chegou de uma imobiliária");
    await expect(card).toContainText("O código agora é IM-0001. As anotações internas não vieram.");
    await expect(card).toContainText("A autorização era da imobiliária e chegou encerrada no dia da sua saída.");
    await expect(region(page, "Fotos").getByRole("listitem", { name: /^Foto \d de 3$/ })).toHaveCount(3);
    await expect(region(page, "Fotos")).toContainText("Fachada inventada");
    await card.getByRole("button", { name: "Já conferi" }).click();
    await expect(card.getByRole("button", { name: "Já conferi" })).toHaveCount(0);
    await expect(card.getByRole("heading")).toBeFocused();
    expect(await get(bruno, "/properties?arrival=pending")).toEqual([]);
  });

  await test.step("the agency reads the same as before, and cannot tell that it arrived", async () => {
    expect(await ofTheAgency()).toEqual(readByTheAgency);
    expect(propertyCopies(departure)).toEqual({ [goes]: "arrived" });
  });

  await test.step("one more round brings only the one whose rental ended, and nothing twice", async () => {
    endRental(inForce.id);
    await routinesUntil(async () => (await propertiesIn(bruno)).length > 1);
    expect((await propertiesIn(bruno)).map(({ title }) => title).sort()).toEqual(["Casa Inventada Alugada", title].sort());
    expect(await photosIn(bruno, arrived)).toHaveLength(3);
    expect(await namesIn(bruno)).toEqual([celia.name, rui.name, tiago.name].sort());
    expect(propertyCopies(departure)).toEqual({ [goes]: "arrived", [rented]: "arrived" });
  });
});

test("who asked to be erased does not arrive with the properties, and who was erased only in the agency does", async ({ context, newContext }) => {
  const { bruno, owner, broker } = await signUpTeam(context, newContext);
  const people = [];
  for (const name of ["Nara Inventada", "Olga Inventada", "Davi Inventado", "Lia Inventada", "Teo Inventado", "Hugo Inventado"]) people.push(await register(bruno, name));
  const [nara, olga, davi, lia, teo, hugo] = people;
  const titles = { nara: "Casa Inventada da Praia", both: "Sobrado Inventado da Serra", lia: "Lote Inventado do Morro", hugo: "Chácara Inventada do Vale" };
  const ofNara = await registerProperty(bruno, titles.nara, [nara]);
  const ofBoth = await registerProperty(bruno, titles.both, [olga, davi]);
  const ofLia = await registerProperty(bruno, titles.lia, [lia]);
  const ofHugo = await registerProperty(bruno, titles.hugo, [hugo]);
  const [photo] = await photosOf(bruno, "tomato");
  for (const id of [ofNara, ofBoth, ofHugo]) await sendPhotos(bruno, id, [photo]);
  await sendFile(bruno, `/properties/${ofNara}/documents?kind=other`, pdf("planta-inventada"));
  await authorize(bruno, ofBoth, olga, "Corretora Inventada do Papel", pdf("autorizacao-da-olga"));
  await end(bruno, ofLia, await rent(bruno, ofLia, lia, teo), thisMonth);

  const departure = await leave(bruno, broker.password);
  const copies = () => propertyCopies(departure);
  await routinesUntil(async () => Object.keys(copies()).length === 4);

  const ofTheAgency = () => databaseDump().split("\n").find((line) => line.startsWith("INSERT INTO customers.contacts ") && line.includes(hugo.id));

  await test.step("the agency records the four requests, which erase only its own copy, before any answer", async () => {
    expect(ofTheAgency()).toContain(hugo.name);
    for (const { id } of [nara, olga, lia, hugo]) {
      const items = await get<Schemas["ErasureItemsDto"]>(context, `/contacts/${id}/erasure-items`);
      await send(context, "POST", `/member-departures/${departure}/customers/${id}/requests`, {
        kind: "erasure",
        current_password: owner.password,
        erased_property_ids: items.properties.filter((one) => !one.has_other_owners).map((one) => one.id),
        erased_authorization_ids: items.erased_property_authorizations.flatMap(({ ids }) => ids),
        erased_rental_file_ids: items.erased_rental_files.map((one) => one.id),
      } satisfies Schemas["RecordCustomerRequestBody"]);
    }
    // At once, or by the routine when the package was not checked yet.
    await routinesUntil(async () => !ofTheAgency()?.includes(hugo.name));
    expect(ofTheAgency()).toContain("Pessoa removida");
    expect(copies()).toEqual({ [ofNara]: "waiting", [ofBoth]: "waiting", [ofLia]: "waiting", [ofHugo]: "waiting" });
  });

  const requests = () => get<Request[]>(bruno, `/departures/${departure}/requests`);
  // The answer takes the name away.
  const asked = new Map((await requests()).map(({ id, customer_name }) => [customer_name?.split(" ")[0], id]));
  const answerTo = (customer: Customer, body: Schemas["AnswerCustomerRequestBody"]) =>
    send<Schemas["AnsweredCustomerRequestDto"]>(bruno, "POST", `/departures/${departure}/requests/${asked.get(customer.name.split(" ")[0])}/answer`, body);
  const done = { answer: "done", current_password: broker.password, saw_arrival: false } as const;

  await test.step("still without an account, who left erases the only owner of a property, which goes too", async () => {
    const page = await bruno.newPage();
    await page.goto(`/configuracoes/seguranca/saidas/${departure}`);
    await button(page, /^Apagar dados: .* Nara/).click();
    const sheet = page.getByRole("dialog");
    await expect(sheet).toContainText("Se esta pessoa é a única proprietária de um imóvel que ainda não chegou à sua conta");
    await sheet.getByLabel("Senha atual", { exact: true }).fill(broker.password);
    await sheet.getByRole("button", { name: "Apagar dados" }).click();
    await expect(page.getByText("Dados apagados.")).toBeVisible();
    await page.close();
    expect(copies()).toEqual({ [ofNara]: "erased", [ofBoth]: "waiting", [ofLia]: "waiting", [ofHugo]: "waiting" });
  });

  await test.step("one of two owners leaves alone, and a rental that ended this month keeps the other for 5 years", async () => {
    expect(await answerTo(olga, done)).toEqual({ kept_until: null, waits_for_rental: false });
    const until = `${Number(thisMonth.slice(0, 4)) + 5}${thisMonth.slice(4)}`;
    expect(await answerTo(lia, done)).toEqual({ kept_until: until, waits_for_rental: false });
    const read = (await requests()).find(({ id }) => id === asked.get("Lia"));
    expect(read).toMatchObject({ answer: "done", kept_until: until });
    expect(copies()).toMatchObject({ [ofBoth]: "waiting", [ofLia]: "waiting" });
  });

  await test.step("the fourth is contested, and what waits is kept", async () => {
    await answerTo(hugo, { answer: "contested", reason: "Motivo inventado", saw_document: false });
    expect(copies()).toMatchObject({ [ofHugo]: "waiting" });
  });

  await test.step("in the new account arrive only who may, and their properties", async () => {
    await send(bruno, "POST", "/workspaces", { name: broker.account, document_type: "cpf", document: broker.cpf });
    await routinesUntil(async () => {
      const found = await propertiesIn(bruno);
      const photos = await Promise.all(found.map(({ id }) => photosIn(bruno, id)));
      return found.length === 2 && photos.flat().length === 2;
    });
    const found = await propertiesIn(bruno);
    expect(found.map(({ title }) => title).sort()).toEqual([titles.both, titles.hugo].sort());
    expect(await namesIn(bruno)).toEqual([davi.name, hugo.name, teo.name].sort());
    expect(copies()).toEqual({ [ofNara]: "erased", [ofBoth]: "arrived", [ofLia]: "waiting", [ofHugo]: "arrived" });
    const idOf = (title: string) => found.find((one) => one.title === title)!.id;
    expect((await ownersOf(bruno, idOf(titles.both))).map(({ name }) => name)).toEqual([davi.name]);
    expect(await get(bruno, `/properties/${idOf(titles.both)}/authorizations`)).toEqual([]);
    expect((await ownersOf(bruno, idOf(titles.hugo))).map(({ name }) => name)).toEqual([hugo.name]);

    const parts = ["", "/owners", "/photos", "/documents", "/authorizations", "/rentals", "/arrival", "/history?per_page=100"];
    const answers = JSON.stringify([
      await Promise.all(found.flatMap(({ id }) => parts.map((part) => get(bruno, `/properties/${id}${part}`)))),
      await get(bruno, "/contacts?per_page=100"),
      (await call(bruno, "GET", `/departures/${departure}`)).body,
      await requests(),
      found,
    ]);
    const erased = [nara, olga, lia].flatMap(({ id, name, whatsapp, cpf }) => [id, name, whatsapp, cpf]);
    for (const secret of [...erased, titles.nara, titles.lia, "autorizacao-da-olga"]) expect(answers.includes(secret), secret).toBe(false);
  });
});
