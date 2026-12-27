import { expect, it } from "vitest";
import type { Property } from "./api/use-properties";
import { flat } from "./test-support";
import { textToSend } from "./text-to-send";

const signature = "Ana Exemplo, CRECI-GO 00000";

// Every field, so that a new one of the API stops the types here until somebody decides if a customer reads it.
const full: Required<Property> = {
  id: "ID INVENTADO",
  version: 7001,
  code: "IM-0042",
  status: "available",
  title: "Casa da Bia Inventada",
  automatic_title: "TÍTULO AUTOMÁTICO",
  title_is_manual: true,
  purpose: "sale_and_rent",
  category: "apartment",
  sale_price_cents: 65_000_000,
  accepts_financing: true,
  accepts_exchange: true,
  rent_cents: 250_000,
  guarantees: ["deposit"],
  available_from: "2031-01-02",
  condominium_fee_cents: 48_000,
  property_tax_cents: 7_002,
  property_tax_period: "yearly",
  monthly_total_cents: 7_003,
  private_area: "82.5",
  total_area: "7004",
  total_area_unit: "square_meter",
  bedrooms: 3,
  suites: 1,
  bathrooms: 7005,
  parking_spaces: 2,
  rooms: null,
  floors: 7006,
  floor: 7007,
  built_in: 7008,
  furnished: true,
  private_bathroom: true,
  condominium_name: "Residencial Inventado",
  zip_code: "70090000",
  street: "Rua Inventada",
  number: "7010",
  complement: "Fundos",
  block: "Bloco B",
  unit: "Unidade 302",
  district: "Setor Bueno",
  city: "Goiânia",
  state: "GO",
  reference_points: ["Ao lado da padaria inventada"],
  description: "Descrição inventada",
  private_notes: "Anotação inventada",
  missing: ["price"],
  can_manage: true,
  has_price_history: true,
  has_referrals: true,
  anonymized_at: null,
  may_be_repeated_of: [{ id: "OUTRO", code: "IM-7011", title: "Outro inventado", district: "Outro bairro" }],
  listing: {
    belongs_to: "captor",
    captor: { name: "Caio Captador" },
    following_captor_id: "CAPTADOR",
    is_captor: true,
    sees_everything: true,
    can_edit: true,
    can_change_captor: true,
  },
  site: { is_checked: false, can_check: true, checkers: ["Quem confere o site"] },
  created_at: "2031-02-03T15:00:00Z",
  updated_at: "2031-04-05T15:00:00Z",
};

it("has only what is on the list, with every field of the property filled", () => {
  // Of other parts of the product: they do not come in the property, and stay out if they come one day.
  const others = { owners: [{ name: "Dona Inventada" }], registry_number: "70120", fee_cents: 70_130, authorization: "in_force" };
  expect(textToSend({ ...full, ...others }, signature)).toBe(
    [
      "Apartamento de 3 quartos, Setor Bueno, Goiânia.",
      "1 suíte, 2 vagas.",
      "Área privativa: 82,5 m².",
      "Venda: R$ 650.000,00.",
      "Aluguel: R$ 2.500,00 por mês.",
      "Condomínio: R$ 480,00 por mês.",
      "Código IM-0042.",
      "Ana Exemplo, CRECI-GO 00000.",
    ].join("\n"),
  );
});

it.each<[string, Partial<Property>, string[]]>([
  ["no price, and does not invent one", { sale_price_cents: null }, []],
  ["only the price of the purpose", { purpose: "rent", rent_cents: 250_000 }, ["Aluguel: R$ 2.500,00 por mês."]],
])("with %s", (_, change, prices) => {
  const lines = textToSend({ ...flat, ...change }, signature).split("\n");
  expect(lines.filter((line) => /^(Venda|Aluguel)|preço/i.test(line))).toEqual(prices);
});

it("leaves out what is empty, and gives the land in its own unit", () => {
  const land = { bedrooms: null, suites: null, parking_spaces: null, private_area: null, condominium_fee_cents: null };
  const farm: Property = { ...flat, ...land, category: "farm", total_area: "12.5", total_area_unit: "hectare" };
  expect(textToSend(farm, signature)).toBe(
    "Fazenda, Setor Bueno, Goiânia.\nÁrea do terreno: 12,5 hectares.\nVenda: R$ 650.000,00.\nCódigo IM-0042.\nAna Exemplo, CRECI-GO 00000.",
  );
  expect(textToSend({ ...farm, category: "office", rooms: 3 }, signature)).toContain("\n3 salas.\n");
});
