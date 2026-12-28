import { expect, it } from "vitest";
import { canMatch, priceText, reasonsOfContact, reasonsOfProperty, type PropertySearch } from "./search-text";

const nothing: PropertySearch = { districts: [], categories: [] };
const whole: PropertySearch = {
  purpose: "rent",
  state: "SP",
  city: "sao paulo",
  districts: ["moema", "Pinheiros"],
  categories: ["apartment", "studio"],
  bedrooms_from: 2,
  price_from_cents: 200_000,
  price_to_cents: 350_000,
};
const flat = { category: "apartment", city: "São Paulo", district: "Moema", bedrooms: 3 } as const;

it("gives one reason for each field that is filled, with the words of the property", () => {
  expect(reasonsOfProperty(whole, flat)).toEqual([
    "Para alugar",
    "Cidade: São Paulo",
    "Bairro: Moema",
    "Apartamento",
    "3 quartos",
    "Preço dentro do que procura",
  ]);
  expect(reasonsOfContact(whole, flat)).toEqual([
    "Quer alugar",
    "Cidade: São Paulo",
    "Bairro: Moema",
    "Quer apartamento",
    "Quer 2 quartos ou mais",
    "Pode pagar de R$ 2.000,00 a R$ 3.500,00 por mês",
  ]);
  expect(reasonsOfProperty(nothing, flat)).toEqual([]);
  expect(reasonsOfContact({ ...nothing, bedrooms_from: 1 }, flat)).toEqual(["Quer 1 quarto ou mais"]);
});

it.each([
  [{ price_to_cents: 50_000_000, purpose: "sale" }, "Até R$ 500.000,00"],
  [{ price_from_cents: 30_000_000, purpose: "sale" }, "A partir de R$ 300.000,00"],
  [{ purpose: "sale" }, ""],
] satisfies [Partial<PropertySearch>, string][])("writes the price of %o", (price, text) => {
  expect(priceText({ ...nothing, ...price })).toBe(text);
});

it("matches nothing with nothing filled, or with only comprar or alugar", () => {
  expect([nothing, { ...nothing, purpose: "sale" as const }].map(canMatch)).toEqual([false, false]);
  const each: Partial<PropertySearch>[] = [
    { state: "SP", city: "São Paulo" },
    { categories: ["house"] },
    { bedrooms_from: 1 },
    { purpose: "rent", price_to_cents: 1 },
  ];
  expect(each.every((filled) => canMatch({ ...nothing, ...filled }))).toBe(true);
});
