import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { PriceText } from "./components/price-text";
import { emptyDetails, parseArea, toDetailsBody } from "./details";
import { areaUnitOf, hasField, type CategoryField } from "./fields";
import { automaticTitle, formatArea, formatPlace, mainFeatures } from "./format";
import { categoryGroups, categoryLabels, keysOf } from "./options";
import { flat, summary } from "./test-support";

const priceOf = (...props: Parameters<typeof PriceText>) => render(<PriceText {...props[0]} />).container.textContent;

describe("fields by category", () => {
  const all: CategoryField[] = ["private_area", "bedrooms", "suites", "bathrooms", "private_bathroom", "rooms", "floors", "parking_spaces", "floor", "built_in", "furnished", "condominium_name"];
  const living = "private_area bedrooms suites bathrooms";

  it.each([
    [["apartment", "studio", "flat", "loft", "penthouse"], `${living} parking_spaces floor built_in furnished condominium_name`],
    [["house", "townhouse"], `${living} parking_spaces built_in furnished`],
    [["condominium_house"], `${living} parking_spaces built_in furnished condominium_name`],
    [["office", "store", "floor_slab", "commercial_point"], "private_area bathrooms private_bathroom rooms floors parking_spaces floor built_in furnished condominium_name"],
    [["lot", "land"], "condominium_name"],
    [["smallholding", "country_place", "farm"], `${living} built_in furnished condominium_name`],
  ] as const)("follows the table of the spec for %s", (categories, expected) => {
    for (const category of categories) {
      expect(all.filter((field) => hasField(category, field)).join(" "), category).toBe(expected);
    }
  });

  it("puts each of the 17 categories in one group, and only the rural ones in hectares", () => {
    const grouped = categoryGroups.flatMap(({ categories }) => categories);
    expect(grouped.toSorted()).toEqual(keysOf(categoryLabels).toSorted());
    expect(grouped).toHaveLength(17);
    expect(grouped.filter((category) => areaUnitOf(category) === "hectare")).toEqual(["smallholding", "country_place", "farm"]);
  });
});

describe("areas", () => {
  it("reads what a person types and refuses what could be another number", () => {
    expect(["82,5", "82", "1.234,56", " 450 "].map((text) => parseArea(text, 2))).toEqual(["82.5", "82", "1234.56", "450"]);
    for (const refused of ["0", "0,00", "-1", "82.5", "82,555", "abc", "", "82,"]) expect(parseArea(refused, 2), refused).toBeUndefined();
    expect([parseArea("12,3456", 4), parseArea("1,23456", 4)]).toEqual(["12.3456", undefined]);
  });

  it("never sends the m² typed for a lot as the hectares of a farm", () => {
    const details = { ...emptyDetails, total_area_m2: "450", bedrooms: "3" };
    expect(toDetailsBody(details, "lot")).toEqual({ total_area: "450" });
    expect(toDetailsBody(details, "farm")).toMatchObject({ total_area: null, bedrooms: 3 });
  });

  it("shows the unit", () => {
    expect([formatArea("82.50", "square_meter"), formatArea("12.5", "hectare"), formatArea("1", "hectare")]).toEqual([
      "82,5 m²",
      "12,5 hectares",
      "1 hectare",
    ]);
  });
});

it("lists the main features of each category, and leaves out the missing ones", () => {
  expect(mainFeatures(summary())).toBe("82 m² · 3 quartos · 2 vagas");
  expect(mainFeatures(summary({ bedrooms: 1, private_area: null, parking_spaces: 0 }))).toBe("1 quarto");
  expect(mainFeatures(summary({ category: "lot", private_area: null, total_area: "450", bedrooms: null, parking_spaces: null }))).toBe("450 m²");
  expect(mainFeatures(summary({ category: "office", private_area: "60", rooms: 2, bedrooms: null, parking_spaces: 1 }))).toBe("60 m² · 2 salas · 1 vaga");
  expect(mainFeatures(summary({ category: "farm", total_area: "12.5", total_area_unit: "hectare", private_area: "90", bedrooms: 4, parking_spaces: null }))).toBe("12,5 hectares");
});

it("writes the automatic title as the API does", () => {
  expect([null, 0, 1, 3].map((bedrooms) => automaticTitle("apartment", bedrooms, "Setor Bueno"))).toEqual([
    "Apartamento, Setor Bueno",
    "Apartamento, Setor Bueno",
    "Apartamento de 1 quarto, Setor Bueno",
    "Apartamento de 3 quartos, Setor Bueno",
  ]);
});

it("names only the city of a property without a district", () => {
  expect(formatPlace({ district: "Centro", city: "Goiânia" })).toBe("Centro, Goiânia");
  expect(formatPlace({ district: "", city: "Goiânia" })).toBe("Goiânia");
});

describe("price", () => {
  const rent = { purpose: "rent", rent_cents: 250_000, monthly_total_cents: 308_000 } as const;
  const noCharges = { condominium_fee_cents: null, property_tax_cents: null, property_tax_period: null };

  it("adds the charges to a rent, and says which", () => {
    expect(priceOf({ property: rent })).toBe("R$ 2.500,00 por mêsR$ 3.080,00 por mês com encargos");
    expect(priceOf({ property: rent, charges: flat })).toContain("R$ 3.080,00 por mês com condomínio e IPTU");
    expect(priceOf({ property: rent, charges: { ...noCharges, condominium_fee_cents: 58_000 } })).toContain("com condomínio");
    expect(priceOf({ property: { ...rent, monthly_total_cents: 250_000 } })).toBe("R$ 2.500,00 por mês");
  });

  it("never adds them to a sale", () => {
    expect(priceOf({ property: flat, charges: flat })).toBe(
      "R$ 650.000,00Condomínio R$ 480,00 por mês · IPTU R$ 1.200,00 por ano",
    );
  });

  it("tells the two apart, and says when there is none", () => {
    expect(priceOf({ property: { ...rent, purpose: "sale_and_rent", sale_price_cents: 65_000_000, monthly_total_cents: null } })).toBe(
      "Venda R$ 650.000,00Locação R$ 2.500,00 por mês",
    );
    expect(priceOf({ property: { purpose: "sale" } })).toBe("Preço não informado");
  });
});
