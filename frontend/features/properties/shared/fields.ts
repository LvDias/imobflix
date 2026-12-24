import { hasRent, hasSale, type Category, type Purpose } from "./options";

type Family = "apartment" | "house" | "commercial" | "land" | "rural";

const families: Record<Category, Family> = {
  apartment: "apartment",
  studio: "apartment",
  flat: "apartment",
  loft: "apartment",
  penthouse: "apartment",
  house: "house",
  townhouse: "house",
  condominium_house: "house",
  office: "commercial",
  store: "commercial",
  floor_slab: "commercial",
  commercial_point: "commercial",
  lot: "land",
  land: "land",
  smallholding: "rural",
  country_place: "rural",
  farm: "rural",
};

export const familyOf = (category: Category) => families[category];
export const areaUnitOf = (category: Category) => (familyOf(category) === "rural" ? "hectare" : "square_meter");

// What a deal takes from the category, as `building_use` in the crate. Change both together.
export function dealUseOf(category: Category) {
  const family = familyOf(category);
  if (family === "commercial") return "commercial";
  return family === "apartment" || family === "house" ? "residential" : null;
}

const exceptLand: Family[] = ["apartment", "house", "commercial", "rural"];
const forLiving: Family[] = ["apartment", "house", "rural"];

// The table of the spec, as in backend/crates/properties/src/enterprise/value_objects/field.rs. Change both together.
const fieldFamilies = {
  private_area: exceptLand,
  bedrooms: forLiving,
  suites: forLiving,
  bathrooms: exceptLand,
  private_bathroom: ["commercial"],
  rooms: ["commercial"],
  floors: ["commercial"],
  parking_spaces: ["apartment", "house", "commercial"],
  floor: ["apartment", "commercial"],
  built_in: exceptLand,
  furnished: exceptLand,
} satisfies Record<string, Family[]>;

export type CategoryField = keyof typeof fieldFamilies | "condominium_name";
export type SaleField = "sale_price_cents" | "accepts_financing" | "accepts_exchange";
export type RentField = "rent_cents" | "guarantees" | "available_from";

export function hasField(category: Category, field: CategoryField) {
  if (field === "condominium_name") return familyOf(category) !== "house" || category === "condominium_house";
  const allowed: Family[] = fieldFamilies[field];
  return allowed.includes(familyOf(category));
}

export const purposeHasField = (purpose: Purpose, field: SaleField | RentField) =>
  field === "sale_price_cents" || field === "accepts_financing" || field === "accepts_exchange"
    ? hasSale(purpose)
    : hasRent(purpose);

export const privateAreaLabel = (category: Category) =>
  ["apartment", "commercial"].includes(familyOf(category)) ? "Área privativa" : "Área construída";
export const totalAreaLabel = (category: Category) =>
  ["apartment", "commercial"].includes(familyOf(category)) ? "Área total" : "Área do terreno";
