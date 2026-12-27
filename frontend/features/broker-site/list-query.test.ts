import { describe, expect, it } from "vitest";
import { onlyKnown, pricesOf, readFilters, readReais, toApiQuery, withFilters } from "./list-query";

describe("readReais", () => {
  it.each([
    ["500000", 500_000],
    ["500.000", 500_000],
    ["R$ 1.250.000,00", 1_250_000],
    ["2500,0", 2_500],
    ["0", 0],
  ])("reads %s", (text, amount) => expect(readReais(text)).toBe(amount));

  it.each(["", "abc", "-1", "500,50", "50.00", "1.2.3", "0.500", "1e5", "9999999999999"])("refuses %j", (text) =>
    expect(readReais(text)).toBeUndefined(),
  );
});

it("reads every filter of the address and asks the API for them", () => {
  const filters = readFilters({
    finalidade: "alugar",
    tipo: "apartment",
    cidade: "Goiânia",
    bairro: ["Setor Bueno", "Outro"],
    "preco-de": "1.000",
    "preco-ate": "3000",
    quartos: "2",
    vagas: "1",
    ordem: "maior-area",
    pagina: "3",
  });
  expect(toApiQuery(filters)).toEqual({
    purpose: "rent",
    category: "apartment",
    city: "Goiânia",
    district: "Setor Bueno",
    min_price_cents: 100_000,
    max_price_cents: 300_000,
    min_bedrooms: 2,
    min_parking_spaces: 1,
    sort: "area_desc",
    page: 3,
  });
  const address = withFilters("/imoveis", filters);
  expect(readFilters(Object.fromEntries(new URL(address, "http://site").searchParams))).toEqual(filters);
});

it("ignores what it does not know, also the names every object has", () => {
  expect(
    readFilters({ finalidade: "trocar", tipo: "constructor", quartos: "9", vagas: "-1", ordem: "toString", pagina: "1.5", x: "1" }),
  ).toEqual({ page: 1 });
  expect(readFilters({ pagina: "0" }).page).toBe(1);
});

it("orders by area only inside one type", () => {
  expect(readFilters({ ordem: "maior-area" }).sort).toBeUndefined();
  const filters = readFilters({ ordem: "maior-area", tipo: "farm", bairro: "Centro" });
  expect(filters.sort).toBe("maior-area");
  const facets = { categories: [{ category: "house" as const, count: 1 }], cities: [], districts: [{ name: "Centro", count: 1 }] };
  expect(onlyKnown(filters, facets)).toEqual({ page: 1, district: "Centro" });
  expect(onlyKnown({ page: 1, city: "Goiânia", district: "Setor Bueno" }, facets)).toEqual({ page: 1 });
});

it("does not ask for prices that are wrong or changed over", () => {
  expect(pricesOf(readFilters({ "preco-de": "x" }))).toMatchObject({ isFromWrong: true, isReversed: false });
  const reversed = readFilters({ "preco-de": "900", "preco-ate": "100" });
  expect(pricesOf(reversed).isReversed).toBe(true);
  expect(toApiQuery(reversed)).toMatchObject({ min_price_cents: undefined, max_price_cents: undefined });
});

it("leaves the first page out of the address", () => {
  expect(withFilters("/imoveis", { page: 1 })).toBe("/imoveis");
  expect(withFilters("/imoveis", { page: 2, purpose: "sale" })).toBe("/imoveis?finalidade=comprar&pagina=2");
});
