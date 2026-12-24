import { randomUUID } from "node:crypto";
import type { BrowserContext } from "@playwright/test";
import { agencyApiUrl, databaseDump, serviceLogs, webUrl } from "./stack";
import { call, expect, get, joinAccount, send, shownAccount, signUpAgency, signUpOwner, test, type Schemas } from "./test";

test.describe.configure({ timeout: 180_000 });

// Written from the contract, before the API: these become `Schemas[...]` with the types of the backend.
type Property = Record<string, unknown> & { id: string; version: number; code: string; title: string; missing: string[] };
type Item = { id: string; code: string };
type Price = { kind: string; from_cents?: number | null; to_cents?: number | null; changed_by?: { name: string } | null };
type Change = { kind: string; sections?: string[]; from_status?: string; to_status?: string; price?: Price; changed_by?: { name: string } | null };
type Match = Item & { reason: string };
type Failure = Schemas["ErrorBody"];

const place = { state: "GO", city: "Goiânia", district: "Setor Bueno" };
const flat = { purpose: "sale", category: "apartment", ...place };
const fresh = (data: object = {}) => ({ action_id: randomUUID(), ...flat, ...data });

const register = (context: BrowserContext, data: object = {}) => send<Property>(context, "POST", "/properties", fresh(data));
const read = (context: BrowserContext, id: string) => get<Property>(context, `/properties/${id}`);
const refusal = ({ status, body }: { status: number; body: Failure }) => [status, body.error.code, body.error.field ?? null];
const invalid = (field: string) => [422, "validation_error", field];

async function edit(context: BrowserContext, id: string, data: object) {
  const { version } = await read(context, id);
  return send<Property>(context, "PATCH", `/properties/${id}`, { version, ...data });
}

/** A refused edit, which must leave the property as it was. */
async function refuseEdit(context: BrowserContext, id: string, data: object) {
  const before = await read(context, id);
  const answer = await call<Failure>(context, "PATCH", `/properties/${id}`, { version: before.version, ...data });
  expect(await read(context, id)).toEqual(before);
  return answer;
}

async function putStatus(context: BrowserContext, id: string, status: string) {
  const { version } = await read(context, id);
  return call<Failure>(context, "PUT", `/properties/${id}/status`, { version, status });
}

const remove = async (context: BrowserContext, id: string) =>
  (await call(context, "DELETE", `/properties/${id}?version=${(await read(context, id)).version}`)).status;

const search = async (context: BrowserContext, query: Record<string, string> = {}) =>
  (await get<Item[]>(context, `/properties?${new URLSearchParams(query)}`)).map(({ id }) => id);

/** Every route of a property, with a body that is valid. */
const routes = (id: string): [method: string, path: string, body?: object][] => [
  ["GET", "/properties"],
  ["POST", "/properties", fresh()],
  ["GET", "/properties/places"],
  ["POST", "/properties/matches", { zip_code: "74000000", number: "10" }],
  ["GET", "/properties/removed"],
  ...ofOne(id),
];
const ofOne = (id: string): [method: string, path: string, body?: object][] => [
  ["GET", `/properties/${id}`],
  ["PATCH", `/properties/${id}`, { version: 1, bedrooms: 1 }],
  ["PUT", `/properties/${id}/status`, { version: 1, status: "reserved" }],
  ["GET", `/properties/${id}/price-changes`],
  ["GET", `/properties/${id}/history`],
  ["DELETE", `/properties/${id}?version=1`],
  ["POST", `/properties/${id}/restoration`],
];

async function expectAll(context: BrowserContext, asked: ReturnType<typeof routes>, status: number, code: string) {
  for (const [method, path, body] of asked) {
    const answer = await call<Failure>(context, method, path, body);
    expect([answer.status, answer.body.error.code], `${method} ${path}`).toEqual([status, code]);
  }
}

test("a flat is registered with only what is required, then completed, and keeps who changed what", async ({ context, newContext }) => {
  const ana = await signUpOwner(context, "Ana");
  const biaContext = await newContext();
  const bia = await joinAccount(context, biaContext, "Bia", "broker");
  const mark = `Marca${Date.now()}`;

  expect(refusal(await call<Failure>(context, "POST", "/properties", fresh({ action_id: undefined })))).toEqual([422, "validation_error", null]);
  for (const field of Object.keys(flat)) {
    const refused = await call<Failure>(context, "POST", "/properties", fresh({ [field]: undefined }));
    expect(refusal(refused)).toEqual(invalid(field));
  }
  expect(await search(context, { status: "all" })).toEqual([]);

  const { id, code } = await register(context);
  expect(code).toMatch(/^IM-\d{4}$/);
  expect(await read(context, id)).toMatchObject({
    ...flat,
    title: "Apartamento, Setor Bueno",
    title_is_manual: false,
    status: "available",
    total_area_unit: "square_meter",
    missing: ["price", "area", "bedrooms", "address", "description"],
    can_manage: true,
    has_price_history: false,
  });

  const completed = await edit(context, id, {
    bedrooms: 3, suites: 1, private_area: "82.5", floor: 0, furnished: false,
    zip_code: "74000000", street: `Rua ${mark}`, number: "10",
    description: `Descrição ${mark}`, private_notes: `Anotação ${mark}`, reference_points: [`Praça ${mark}`],
  });
  expect(completed).toMatchObject({ title: "Apartamento de 3 quartos, Setor Bueno", missing: ["price"], floor: 0, furnished: false });
  expect(Number(completed.private_area)).toBe(82.5);
  // What is left out stays, and null clears.
  const cleared = await edit(context, id, { description: null });
  expect(cleared).toMatchObject({ missing: ["price", "description"], street: `Rua ${mark}`, bedrooms: 3 });
  expect(cleared.description ?? null).toBeNull();
  for (const field of Object.keys(flat)) {
    expect(refusal(await refuseEdit(context, id, { [field]: null }))).toEqual(invalid(field));
  }
  expect(refusal(await refuseEdit(context, id, { suites: 4 }))).toEqual(invalid("suites"));
  // Saving the same again is not a change.
  expect(await edit(context, id, { bedrooms: 3 })).toEqual(await read(context, id));
  expect((await read(context, id)).version).toBe(cleared.version);

  await test.step("a title written by hand stays, until it is given back to the system", async () => {
    const byHand = await edit(context, id, { title: "Vista para o parque" });
    expect(byHand).toMatchObject({ title: "Vista para o parque", title_is_manual: true, automatic_title: "Apartamento de 3 quartos, Setor Bueno" });
    expect(await edit(context, id, { bedrooms: 1 })).toMatchObject({ title: "Vista para o parque", automatic_title: "Apartamento de 1 quarto, Setor Bueno" });
    expect(await edit(context, id, { title: null })).toMatchObject({ title: "Apartamento de 1 quarto, Setor Bueno", title_is_manual: false });
  });

  await test.step("a price informed and changed twice has three lines, with who changed each", async () => {
    expect((await edit(context, id, { sale_price_cents: 50_000_000 })).has_price_history).toBe(false);
    expect((await edit(biaContext, id, { sale_price_cents: 48_000_000 })).has_price_history).toBe(true);
    await edit(context, id, { sale_price_cents: 48_000_000, bathrooms: 2 });
    await edit(context, id, { sale_price_cents: 45_000_000 });
    const lines = await get<Price[]>(context, `/properties/${id}/price-changes`);
    expect(lines.map(({ kind, from_cents, to_cents, changed_by }) => [kind, from_cents ?? null, to_cents, changed_by?.name])).toEqual([
      ["sale", 48_000_000, 45_000_000, ana.name],
      ["sale", 50_000_000, 48_000_000, bia.name],
      ["sale", null, 50_000_000, ana.name],
    ]);
  });

  await test.step("of two edits of the same version one is kept, and the other changes nothing", async () => {
    const { version } = await read(context, id);
    const answers = await Promise.all(
      [context, biaContext].map((member, index) => call<Failure>(member, "PATCH", `/properties/${id}`, { version, parking_spaces: index + 1 })),
    );
    expect(answers.map(({ status }) => status).toSorted()).toEqual([200, 409]);
    expect(answers.find(({ status }) => status === 409)!.body.error.code).toBe("conflict");
    expect((await read(context, id)).parking_spaces).toBe(answers[0].status === 200 ? 1 : 2);
    const late = await call<Failure>(context, "PUT", `/properties/${id}/status`, { version, status: "reserved" });
    expect([late.status, (await read(context, id)).status]).toEqual([409, "available"]);
  });

  await test.step("the history names the section, and no value leaves the property", async () => {
    const history = await get<Change[]>(context, `/properties/${id}/history?per_page=100`);
    expect(history.at(-1)).toMatchObject({ kind: "registered", changed_by: { name: ana.name } });
    expect(history.filter(({ kind }) => kind === "price_changed").map(({ price }) => price?.to_cents)).toEqual([45_000_000, 48_000_000, 50_000_000]);
    const sections = history.filter(({ kind }) => kind === "updated").map(({ sections }) => sections!.toSorted());
    expect(sections.at(-1)).toEqual(["description", "features", "location", "private_notes"]);
    expect(JSON.stringify(history)).not.toContain(mark);
    const dump = databaseDump().split("\n");
    expect(dump.filter((line) => line.includes(mark)).length).toBeGreaterThan(0);
    expect(dump.filter((line) => /^INSERT INTO (audit|kernel)\./.test(line) && line.includes(mark))).toEqual([]);
    expect(serviceLogs("api")).not.toContain(mark);
  });
});

test("codes are never given twice, not even at the same moment or after a removal", async ({ context }) => {
  await signUpOwner(context, "Ana");
  const created = await Promise.all(Array.from({ length: 5 }, () => register(context)));
  const last = created.toSorted((one, other) => one.code.localeCompare(other.code)).at(-1)!;
  expect(await remove(context, last.id)).toBe(204);
  const next = await register(context);
  expect(new Set([...created, next].map(({ code }) => code)).size).toBe(6);
  expect(next.code > last.code).toBe(true);

  // A double click has the same action: one property, and no code spent.
  const twice = fresh({ bedrooms: 2 });
  const [first, again] = await Promise.all([1, 2].map(() => send<Property>(context, "POST", "/properties", twice)));
  expect(again).toEqual(first);
  expect((await send<Property>(context, "POST", "/properties", { ...twice, bedrooms: 5 })).bedrooms).toBe(2);
  expect(await search(context)).toHaveLength(6);
  const number = ({ code }: Item) => Number(code.replace("IM-", ""));
  expect([number(first), number(await register(context))]).toEqual([number(next) + 1, number(next) + 2]);

  expect(await remove(context, first.id)).toBe(204);
  expect((await call(context, "POST", "/properties", twice)).status).toBe(404);
});

const living = ["private_area", "total_area", "bedrooms", "suites", "bathrooms", "built_in", "furnished"];
const commercial = ["private_area", "total_area", "bathrooms", "private_bathroom", "rooms", "floors", "parking_spaces", "floor", "built_in", "furnished", "condominium_name"];
const fieldsOf: Record<string, string[]> = {
  ...Object.fromEntries(["apartment", "studio", "flat", "loft", "penthouse"].map((one) => [one, [...living, "parking_spaces", "floor", "condominium_name"]])),
  house: [...living, "parking_spaces"],
  townhouse: [...living, "parking_spaces"],
  condominium_house: [...living, "parking_spaces", "condominium_name"],
  ...Object.fromEntries(["office", "store", "floor_slab", "commercial_point"].map((one) => [one, commercial])),
  ...Object.fromEntries(["lot", "land"].map((one) => [one, ["total_area", "condominium_name"]])),
  ...Object.fromEntries(["smallholding", "country_place", "farm"].map((one) => [one, [...living, "condominium_name"]])),
};
const rural = ["smallholding", "country_place", "farm"];
const samples: Record<string, unknown> = {
  private_area: "82.5", total_area: "90.25", bedrooms: 3, suites: 1, bathrooms: 2, private_bathroom: true, rooms: 4, floors: 2,
  parking_spaces: 1, floor: 5, built_in: 2010, furnished: true, condominium_name: "Residencial Inventado",
};

test("each of the 17 categories takes its own fields and refuses the others", async ({ context }) => {
  await signUpOwner(context, "Ana");
  expect(Object.keys(fieldsOf)).toHaveLength(17);
  for (const [category, fields] of Object.entries(fieldsOf)) {
    const all = Object.fromEntries(fields.map((field) => [field, samples[field]]));
    const saved = await register(context, { category, ...all });
    for (const field of fields) {
      const value = field.endsWith("_area") ? Number(saved[field]) : saved[field];
      expect(value, `${category} ${field}`).toBe(field.endsWith("_area") ? Number(samples[field]) : samples[field]);
    }
    expect(saved.total_area_unit, category).toBe(rural.includes(category) ? "hectare" : "square_meter");
    const others = Object.keys(samples).filter((field) => !fields.includes(field));
    const refused = await Promise.all(
      others.map((field) => call<Failure>(context, "POST", "/properties", fresh({ category, [field]: samples[field] }))),
    );
    expect(refused.map(refusal), category).toEqual(others.map(invalid));
  }
  expect(await search(context, { per_page: "100" })).toHaveLength(17);

  expect(Number((await register(context, { category: "farm", total_area: "12.3456" })).total_area)).toBe(12.3456);
  for (const [category, total_area] of [["farm", "1.23456"], ["lot", "1.234"], ["lot", "0"], ["lot", "-1"]]) {
    const refused = await call<Failure>(context, "POST", "/properties", fresh({ category, total_area }));
    expect(refusal(refused), `${category} ${total_area}`).toEqual(invalid("total_area"));
  }
});

test("changing the category or the purpose drops nothing without a yes, and never turns m² into hectares", async ({ context }) => {
  await signUpOwner(context, "Ana");
  const { id } = await register(context, { bedrooms: 3, total_area: "500", sale_price_cents: 50_000_000, accepts_exchange: true });

  const refused = await refuseEdit(context, id, { category: "lot" });
  expect(refusal(refused)).toEqual(invalid("accepts_loss"));
  expect(refused.body.error.message).toMatch(/quartos/i);
  const lot = await edit(context, id, { category: "lot", accepts_loss: true });
  expect(lot).toMatchObject({ category: "lot", title: "Lote, Setor Bueno" });
  expect([lot.bedrooms ?? null, Number(lot.total_area)]).toEqual([null, 500]);

  // The same number again counts as not sent.
  const farm = await edit(context, id, { category: "farm", accepts_loss: true, total_area: "500" });
  expect([farm.total_area ?? null, farm.total_area_unit]).toEqual([null, "hectare"]);
  await edit(context, id, { total_area: "2.5" });
  const land = await edit(context, id, { category: "land", accepts_loss: true, total_area: "25000" });
  expect([Number(land.total_area), land.total_area_unit]).toEqual([25_000, "square_meter"]);

  expect(refusal(await refuseEdit(context, id, { purpose: "rent" }))).toEqual(invalid("accepts_loss"));
  const rented = await edit(context, id, { purpose: "rent", accepts_loss: true, rent_cents: 200_000 });
  expect([rented.sale_price_cents ?? null, rented.accepts_exchange ?? null, rented.rent_cents]).toEqual([null, null, 200_000]);
  const [first] = (await get<Price[]>(context, `/properties/${id}/price-changes`)).filter(({ kind }) => kind === "sale");
  expect([first.from_cents, first.to_cents ?? null]).toEqual([50_000_000, null]);
});

test("rent has its own fields, and its monthly total never enters the price", async ({ context }) => {
  await signUpOwner(context, "Ana");
  const rent = { rent_cents: 250_000, guarantees: ["deposit", "guarantor", "rent_insurance", "capitalization_bond", "investment_fund_shares"], available_from: "2027-02-01" };
  for (const [field, value] of Object.entries(rent)) {
    expect(refusal(await call<Failure>(context, "POST", "/properties", fresh({ [field]: value })))).toEqual(invalid(field));
  }
  for (const [field, value] of Object.entries({ sale_price_cents: 1, accepts_financing: true, accepts_exchange: false })) {
    const refused = await call<Failure>(context, "POST", "/properties", fresh({ purpose: "rent", [field]: value }));
    expect(refusal(refused)).toEqual(invalid(field));
  }
  const alone = await register(context, { purpose: "rent", rent_cents: 250_000 });
  expect(alone.monthly_total_cents ?? null).toBeNull();

  // 1.000,06 a year is 83,338 a month: 2.500,00 + 600,00 + 83,34.
  const both = await register(context, {
    purpose: "sale_and_rent", ...rent, condominium_fee_cents: 60_000, property_tax_cents: 100_006, property_tax_period: "yearly",
  });
  expect(both).toMatchObject({ ...rent, monthly_total_cents: 318_334 });
  expect(both.missing).toContain("price");
  const priced = await edit(context, both.id, { sale_price_cents: 40_000_000 });
  expect(priced).toMatchObject({ sale_price_cents: 40_000_000, monthly_total_cents: 318_334 });
  expect(priced.missing).not.toContain("price");
  const monthly = await edit(context, both.id, { property_tax_cents: 10_000, property_tax_period: "monthly", condominium_fee_cents: 0 });
  expect(monthly.monthly_total_cents).toBe(260_000);

  expect(refusal(await refuseEdit(context, both.id, { property_tax_period: null }))).toEqual(invalid("property_tax_period"));
  expect(refusal(await refuseEdit(context, both.id, { guarantees: ["deposit", "deposit"] }))).toEqual(invalid("guarantees"));
  for (const cents of [0, -1, 100_000_000_000]) {
    expect(refusal(await refuseEdit(context, both.id, { rent_cents: cents }))).toEqual(invalid("rent_cents"));
  }
});

test("the status follows the purpose, and its changes stay in the history", async ({ context }) => {
  const ana = await signUpOwner(context, "Ana");
  const sale = await register(context);
  const rent = await register(context, { purpose: "rent" });
  expect(refusal(await putStatus(context, sale.id, "rented"))).toEqual(invalid("status"));
  expect(refusal(await putStatus(context, rent.id, "sold"))).toEqual(invalid("status"));
  expect((await read(context, sale.id)).status).toBe("available");

  for (const status of ["reserved", "sold"]) expect((await putStatus(context, sale.id, status)).status).toBe(200);
  expect((await putStatus(context, rent.id, "rented")).status).toBe(200);
  expect(refusal(await refuseEdit(context, sale.id, { purpose: "rent", accepts_loss: true }))).toEqual(invalid("purpose"));
  expect(refusal(await refuseEdit(context, rent.id, { purpose: "sale", accepts_loss: true }))).toEqual(invalid("purpose"));
  const changes = (await get<Change[]>(context, `/properties/${sale.id}/history`)).filter(({ kind }) => kind === "status_changed");
  expect(changes.map(({ from_status, to_status, changed_by }) => [from_status, to_status, changed_by?.name])).toEqual([
    ["reserved", "sold", ana.name],
    ["available", "reserved", ana.name],
  ]);
  expect(await search(context)).toEqual([]);
  expect((await putStatus(context, sale.id, "off_market")).status).toBe(200);
  expect(await search(context, { status: "off_market" })).toEqual([sale.id]);
});

test("the list finds by each filter, in the order asked, and never mixes price and rent", async ({ context }) => {
  await signUpOwner(context, "Ana");
  const goiania = { state: "GO", city: "Goiânia" };
  const saoPaulo = { state: "SP", city: "São Paulo" };
  const made: [name: string, data: object][] = [
    ["flat", { sale_price_cents: 50_000_000, private_area: "80", total_area: "400", bedrooms: 3, condominium_name: "Residencial Água Clara", street: "Rua Escondida", private_notes: "Chave na portaria" }],
    ["house", { ...goiania, district: "Jardim América", category: "house", purpose: "sale_and_rent", sale_price_cents: 30_000_000, rent_cents: 200_000, private_area: "120", bedrooms: 2 }],
    ["farm", { state: "GO", city: "Anápolis", district: "Zona Rural", category: "farm", sale_price_cents: 100_000_000, total_area: "2" }],
    ["lot", { category: "lot", total_area: "300" }],
    ["office", { state: "SP", city: "Goiânia", district: "Centro", category: "office", purpose: "rent", rent_cents: 190_000, condominium_fee_cents: 90_000, private_area: "40", rooms: 2 }],
    ["studio", { ...saoPaulo, category: "studio", sale_price_cents: 20_000_000 }],
  ];
  const names = new Map<string, string>();
  const byName: Record<string, Property> = {};
  for (const [name, data] of made) {
    byName[name] = await register(context, data);
    names.set(byName[name].id, name);
  }
  const found = async (query: Record<string, string> = {}) => (await search(context, query)).map((id) => names.get(id));
  expect((await putStatus(context, byName.house.id, "reserved")).status).toBe(200);
  expect((await putStatus(context, byName.studio.id, "sold")).status).toBe(200);

  const cases: [query: Record<string, string>, expected: string[]][] = [
    [{}, ["house", "office", "lot", "farm", "flat"]],
    [{ status: "all" }, ["studio", "house", "office", "lot", "farm", "flat"]],
    [{ status: "sold" }, ["studio"]],
    [{ status: "reserved" }, ["house"]],
    [{ purpose: "sale" }, ["house", "lot", "farm", "flat"]],
    [{ purpose: "rent" }, ["house", "office"]],
    [{ category: "farm" }, ["farm"]],
    [{ state: "SP" }, ["office"]],
    [goiania, ["house", "lot", "flat"]],
    [{ ...goiania, district: "Setor Bueno" }, ["lot", "flat"]],
    [{ ...saoPaulo, district: "Setor Bueno", status: "all" }, ["studio"]],
    [{ bedrooms_from: "2" }, ["house", "flat"]],
    [{ bedrooms_from: "3" }, ["flat"]],
    [{ purpose: "sale", price_from: "30000000", price_to: "50000000" }, ["house", "flat"]],
    [{ purpose: "rent", price_to: "195000" }, ["office"]],
    [{ purpose: "rent", price_from: "195000" }, ["house"]],
    [{ purpose: "sale", sort: "price_asc" }, ["house", "flat", "farm", "lot"]],
    [{ purpose: "sale", sort: "price_desc" }, ["farm", "flat", "house", "lot"]],
    [{ purpose: "rent", sort: "price_asc" }, ["office", "house"]],
    // 2 hectares are 20.000 m², and what has no area goes last both ways.
    [{ status: "all", sort: "area_desc" }, ["farm", "lot", "house", "flat", "office", "studio"]],
    [{ status: "all", sort: "area_asc" }, ["office", "flat", "house", "lot", "farm", "studio"]],
    [{ text: "agua CLARA" }, ["flat"]],
    [{ text: "jardim america" }, ["house"]],
    [{ text: byName.farm.code.toLowerCase() }, ["farm"]],
    [{ text: "IM-3" }, ["farm"]],
    [{ text: "3" }, ["farm", "flat"]],
    [{ state: "GO", city: "goiania", district: "SETOR bueno" }, ["lot", "flat"]],
    [{ text: "Escondida" }, []],
    [{ text: "portaria" }, []],
    [{ text: "%" }, []],
    [{ text: "_" }, []],
    [{ per_page: "2", page: "2" }, ["lot", "farm"]],
  ];
  for (const [query, expected] of cases) expect(await found(query), JSON.stringify(query)).toEqual(expected);

  const { body } = await call<{ data: Record<string, unknown>[]; meta: Schemas["PageMeta"] }>(context, "GET", "/properties?per_page=2&page=2");
  expect(body.meta).toEqual({ page: 2, per_page: 2, total: 5 });
  const [item] = await get<Record<string, unknown>[]>(context, "/properties?text=agua");
  for (const hidden of ["street", "number", "zip_code", "description", "private_notes"]) expect(item).not.toHaveProperty(hidden);

  const refused: [query: Record<string, string>, field: string][] = [
    [{ price_from: "1" }, "purpose"],
    [{ sort: "price_asc" }, "purpose"],
    [{ purpose: "sale", price_from: "2", price_to: "1" }, "price_to"],
    [{ text: "a".repeat(201) }, "text"],
    [{ city: "Goiânia" }, "state"],
    [{ state: "GO", district: "Setor Bueno" }, "city"],
    [{ bedrooms_from: "6" }, "bedrooms_from"],
  ];
  for (const [query, field] of refused) {
    expect(refusal(await call<Failure>(context, "GET", `/properties?${new URLSearchParams(query)}`))).toEqual(invalid(field));
  }
  expect(await get(context, "/properties/places")).toEqual([
    { state: "GO", city: "Anápolis", districts: ["Zona Rural"] },
    { ...goiania, districts: ["Jardim América", "Setor Bueno"] },
    { state: "SP", city: "Goiânia", districts: ["Centro"] },
    { ...saoPaulo, districts: ["Setor Bueno"] },
  ]);
});

test("a repeated address is told with block and unit, never blocks saving, and stays in the account", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const address = { zip_code: "74000000", number: "10", complement: "Torre Sul", block: "A", unit: "101" };
  const known = await register(context, address);
  const matches = (body: object, by = context) => send<Match[]>(by, "POST", "/properties/matches", body);
  const told = async (body: object) => (await matches(body)).map(({ id }) => id);

  expect(await matches(address)).toEqual([{ id: known.id, code: known.code, title: known.title, district: "Setor Bueno", reason: "address" }]);
  const cases: [change: object, repeated: boolean][] = [
    [{ complement: "  TORRE   súl ", block: "a" }, true],
    [{ unit: "102" }, false],
    [{ block: "B" }, false],
    // Compared only when both have them.
    [{ block: undefined, unit: undefined }, true],
    [{ complement: "Torre Norte" }, false],
    [{ complement: undefined }, false],
    [{ number: "11" }, false],
    [{ zip_code: "74000001" }, false],
    [{ zip_code: undefined }, false],
    [{ number: undefined }, false],
    [{ except_id: known.id }, false],
  ];
  for (const [change, repeated] of cases) {
    expect(await told({ ...address, ...change }), JSON.stringify(change)).toEqual(repeated ? [known.id] : []);
  }

  const { id: plain } = await register(context, { zip_code: "74000000", number: "20" });
  expect(await told({ zip_code: "74000000", number: "20" })).toEqual([plain]);
  expect(await told({ zip_code: "74000000", number: "20", complement: "Torre Sul" })).toEqual([]);

  const second = await register(context, address);
  expect((await told(address)).toSorted()).toEqual([known.id, second.id].toSorted());
  expect(await told({ ...address, except_id: second.id })).toEqual([known.id]);
  expect(await remove(context, second.id)).toBe(204);
  expect(await told(address)).toEqual([known.id]);

  const other = await newContext();
  await signUpOwner(other, "Olga");
  expect(await matches(address, other)).toEqual([]);
});

test("a removed property leaves everything, and comes back whole", async ({ context }) => {
  const ana = await signUpOwner(context, "Ana");
  const kept = await register(context, { district: "Centro" });
  const { id, code, version } = await register(context, { sale_price_cents: 50_000_000, bedrooms: 2 });
  await edit(context, id, { bedrooms: 3 });
  const before = await read(context, id);
  expect((await call(context, "DELETE", `/properties/${id}?version=${version}`)).status).toBe(409);
  expect(await remove(context, id)).toBe(204);

  await expectAll(context, ofOne(id).slice(0, -1), 404, "not_found");
  expect(await search(context, { status: "all" })).toEqual([kept.id]);
  expect(await get(context, "/properties/places")).toEqual([{ state: "GO", city: "Goiânia", districts: ["Centro"] }]);
  expect(await get(context, "/properties/removed")).toMatchObject([{ id, code, title: before.title, removed_by: { name: ana.name } }]);

  const restored = await send<Property>(context, "POST", `/properties/${id}/restoration`);
  expect(restored).toMatchObject({ code, bedrooms: 3, sale_price_cents: 50_000_000, status: "available" });
  expect((await call(context, "POST", `/properties/${id}/restoration`)).status).toBe(404);
  expect(await get(context, "/properties/removed")).toEqual([]);
  expect((await get<Change[]>(context, `/properties/${id}/history`)).slice(0, 2).map(({ kind }) => kind)).toEqual(["restored", "removed"]);
  expect(await get(context, `/properties/${id}/price-changes`)).toHaveLength(1);
});

test("each role does what it may, and another account finds nothing", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const [davi, bruno, bia, fabio, other] = await Promise.all(Array.from({ length: 5 }, () => newContext()));
  for (const [member, name, role] of [[davi, "Davi", "admin"], [bruno, "Bruno", "broker"], [bia, "Bia", "assistant"], [fabio, "Fabio", "finance"]] as const) {
    await joinAccount(context, member, name, role);
  }
  const ofAna = await register(context);
  await expectAll(fabio, routes(ofAna.id), 403, "forbidden");
  await expectAll(await newContext(), routes(ofAna.id), 401, "unauthorized");

  const owned = new Map<BrowserContext, string>();
  for (const member of [bruno, bia]) {
    const own = await register(member);
    owned.set(member, own.id);
    await edit(member, ofAna.id, { bedrooms: 2 });
    expect([(await read(member, ofAna.id)).can_manage, (await read(member, own.id)).can_manage]).toEqual([false, true]);
    expect(await remove(member, ofAna.id)).toBe(403);
    expect(await remove(member, own.id)).toBe(204);
    expect((await send<Property>(member, "POST", `/properties/${own.id}/restoration`)).id).toBe(own.id);
    // The admin manages what others registered.
    expect(await remove(davi, own.id)).toBe(204);
  }
  expect(await remove(davi, ofAna.id)).toBe(204);
  expect(await get(davi, "/properties/removed")).toHaveLength(3);
  for (const [member, own] of owned) {
    expect((await get<Item[]>(member, "/properties/removed")).map(({ id }) => id)).toEqual([own]);
    expect((await call(member, "POST", `/properties/${ofAna.id}/restoration`)).status).toBe(404);
  }
  // While it is removed: restoring one that is not gives 404 to anybody.
  await signUpOwner(other, "Olga");
  expect((await call(other, "POST", `/properties/${ofAna.id}/restoration`)).status).toBe(404);
  expect(await get(other, "/properties/removed")).toEqual([]);
  expect((await get<Item[]>(context, "/properties/removed")).map(({ id }) => id)).toContain(ofAna.id);
  expect((await call(davi, "POST", `/properties/${ofAna.id}/restoration`)).status).toBe(200);

  const before = await read(context, ofAna.id);
  await expectAll(other, ofOne(ofAna.id), 404, "not_found");
  for (const path of ["/properties?status=all", "/properties/places", "/properties/removed"]) expect(await get(other, path), path).toEqual([]);
  expect(await read(context, ofAna.id)).toEqual(before);
  // Each account counts its own.
  expect((await register(other)).code).toBe(ofAna.code);
});

test("with the key off, or in an agency, properties do not exist", async ({ context, newContext }) => {
  const enabled = async (by: BrowserContext) =>
    (await get<Schemas["CurrentUserDto"] & { properties_enabled?: boolean }>(by, "/me")).properties_enabled;
  await signUpOwner(context, "Ana");
  const fabio = await newContext();
  await joinAccount(context, fabio, "Fabio", "finance");
  const { id } = await register(context);
  expect(await enabled(context)).toBe(true);

  await test.step("the second API of the stack has the key off, over the same data and session", async () => {
    const off = async (by: BrowserContext, method: string, path: string, data?: object) =>
      by.request.fetch(`${agencyApiUrl}${path}`, { method, data, headers: { Origin: webUrl, ...(await shownAccount(by)) } });
    const me = await off(context, "GET", "/me");
    expect([me.status(), (await me.json()).data.properties_enabled]).toEqual([200, false]);
    // Fabio may not see properties, and is not told that there are any.
    for (const by of [context, fabio]) {
      for (const [method, path, body] of routes(id)) {
        const answer = await off(by, method, path, body);
        expect([answer.status(), ((await answer.json()) as Failure).error.code], `${method} ${path}`).toEqual([404, "not_found"]);
      }
    }
    expect(await search(context)).toEqual([id]);
  });

  await test.step("an agency has none, not even with the key on", async () => {
    const carla = await newContext();
    await signUpAgency(carla, "Carla");
    expect(await enabled(carla)).toBe(false);
    await expectAll(carla, routes(id), 404, "not_found");
  });
});
