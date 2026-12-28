import { expect, it } from "vitest";
import type { Development, FloorPlan, PriceList } from "./api/use-developments";
import { inventado, twoBedrooms } from "./test-support";
import { textToSend } from "./text-to-send";

const signature = "Ana Exemplo, CRECI-GO 00000";
const day = "2031-01-31";

const inForce: PriceList = {
  id: "ID DA TABELA",
  starts_on: "2031-01-01",
  ends_on: "2031-01-31",
  state: "in_force",
  can_remove: false,
  saved_at: "2031-01-01T15:00:00Z",
  saved_by: { name: "Autor Inventado" },
};

// Every field, so that a new one of the API stops the types here until somebody decides if a customer reads it.
const plan: Required<FloorPlan> = {
  id: "ID DA PLANTA",
  version: 7001,
  name: "Planta da Bia, unidade 302",
  category: "apartment",
  availability: "few_units",
  checked_on: "2031-02-02",
  cover: { id: "ID DA CAPA", status: "ready", caption: "Legenda inventada", is_cover: true, created_at: "2031-02-03T15:00:00Z", versions: [] },
  private_area: "65",
  total_area: "7002",
  total_area_unit: "square_meter",
  bedrooms: 2,
  suites: 1,
  bathrooms: 7003,
  private_bathroom: true,
  rooms: null,
  floors: 7004,
  parking_spaces: 2,
  photos_count: 7005,
  price: { price_cents: 59_600_000, down_payment_cents: 700_600, installment_cents: 700_700 },
};
const development: Required<Development> = {
  id: "ID DO EMPREENDIMENTO",
  version: 7008,
  catalog_version: 7009,
  name: "Residencial Inventado",
  developer: { id: "ID DA CONSTRUTORA", name: "Construtora Exemplo", version: 7010, developments_count: 7011 },
  category: "store",
  works: "under_construction",
  delivery_month: "2031-03",
  is_delivery_overdue: true,
  registration_number: "R-1 da matrícula 100",
  differentials: ["Diferencial inventado"],
  zip_code: "70120000",
  street: "Rua Inventada",
  number: "7013",
  complement: "Fundos",
  district: "Setor Bueno",
  city: "Goiânia",
  state: "GO",
  reference_points: ["Ao lado da padaria inventada"],
  description: "Descrição inventada",
  private_notes: "Anotação inventada",
  missing: ["photos"],
  floor_plans: [plan, { ...plan, id: "OUTRA", name: "Outra planta" }],
  has_only_unavailable_plans: false,
  lowest_price_cents: 701_400,
  area_range: { from: "7015", to: "7016", unit: "square_meter" },
  bedrooms_range: { from: 7017, to: 7018 },
  price_list: inForce,
  next_price_list: { ...inForce, id: "PRÓXIMA", starts_on: "2031-02-01", state: "waiting" },
  price_lists_count: 7019,
  can_manage: true,
  created_at: "2031-02-03T15:00:00Z",
  updated_at: "2031-04-05T15:00:00Z",
};

it("has only what is on the list, with every field of the development and of the floor plan filled", () => {
  expect(textToSend(development, plan, signature, day)).toBe(
    [
      "Apartamento de 2 quartos, Residencial Inventado, Setor Bueno, Goiânia.",
      "1 suíte, 2 vagas.",
      "Área privativa: 65 m².",
      "Em obras.",
      "Preço a confirmar com a construtora: R$ 596.000,00.",
      "Registro do empreendimento: R-1 da matrícula 100.",
      "Ana Exemplo, CRECI-GO 00000.",
    ].join("\n"),
  );
});

it.each<[string, Partial<Development>, Partial<FloorPlan>]>([
  ["the list expired", { price_list: { ...inForce, state: "expired" } }, {}],
  ["the list in force does not have it", { price_list: inForce }, { price: null }],
])("says nothing of price when %s", (_, ofDevelopment, ofPlan) => {
  expect(textToSend({ ...development, ...ofDevelopment }, { ...plan, ...ofPlan }, signature, day)).not.toMatch(/preço|R\$/i);
});

it.each<[string, string, Partial<Development>]>([
  ["the list ended after it was read", "2031-02-01", { next_price_list: null }],
  ["the next list started after it was read", "2031-02-01", { price_list: { ...inForce, ends_on: null } }],
])("says nothing of price when %s, and says it until the day before", (_, after, change) => {
  expect(textToSend({ ...development, ...change }, plan, signature, day)).toContain("R$ 596.000,00.");
  expect(textToSend({ ...development, ...change }, plan, signature, after)).not.toMatch(/preço|R\$/i);
});

it("goes on saying the price of a list without a last day", () => {
  const endless = { ...development, price_list: { ...inForce, ends_on: null }, next_price_list: null };
  expect(textToSend(endless, plan, signature, "2040-01-01")).toContain("R$ 596.000,00.");
});

it.each(["R-1 da matrícula 100.", "R-1 da matrícula 100. ", "R-1 da matrícula 100"])("ends the registration %j with one period", (registration_number) => {
  expect(textToSend({ ...development, registration_number }, plan, signature, day)).toContain(
    "\nRegistro do empreendimento: R-1 da matrícula 100.\nAna Exemplo",
  );
});

it("leaves out what is empty, and gives the area and the rooms of the category", () => {
  const empty = { ...inventado, works: null, registration_number: null };
  const lot: FloorPlan = {
    ...twoBedrooms,
    category: "land",
    private_area: null,
    total_area: "360",
    bedrooms: null,
    suites: null,
    parking_spaces: null,
    price: null,
  };
  const place = "Residencial Inventado, Setor Bueno, Goiânia.";
  expect(textToSend(empty, lot, signature, day)).toBe(`Terreno, ${place}\nÁrea do terreno: 360 m².\nAna Exemplo, CRECI-GO 00000.`);
  expect(textToSend(empty, { ...lot, category: "office", total_area: null, rooms: 3 }, signature, day)).toContain(`${place}\n3 salas.\n`);
});
