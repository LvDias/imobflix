import { categoryLabels, type Category } from "./options";
import type { Property, PropertySummary } from "./api/use-properties";
import { familyOf } from "./fields";

type AreaUnit = Property["total_area_unit"];

export const counted = (count: number, one: string, many: string) => `${count} ${count === 1 ? one : many}`;

export const formatNumber = (value: string | number) =>
  Number(value).toLocaleString("pt-BR", { maximumFractionDigits: 4 });

export function formatArea(area: string, unit: AreaUnit) {
  if (unit === "square_meter") return `${formatNumber(area)} m²`;
  return `${formatNumber(area)} ${Number(area) < 2 ? "hectare" : "hectares"}`;
}

// An anonymized property has no district.
export const formatPlace = ({ district, city }: Pick<Property, "district" | "city">) =>
  [district, city].filter(Boolean).join(", ");

type Featured = Pick<
  PropertySummary,
  "bedrooms" | "category" | "parking_spaces" | "private_area" | "rooms" | "total_area" | "total_area_unit"
>;

type Measured = Pick<Featured, "category" | "private_area" | "total_area" | "total_area_unit">;

export function mainArea({ category, private_area, total_area, total_area_unit }: Measured) {
  const family = familyOf(category);
  return family === "land" || family === "rural"
    ? total_area && formatArea(total_area, total_area_unit)
    : private_area && formatArea(private_area, "square_meter");
}

export function mainFeatures(property: Featured) {
  const { bedrooms, category, parking_spaces, rooms } = property;
  const family = familyOf(category);
  const area = mainArea(property);
  if (family === "land" || family === "rural") return area || "";
  const spaces = family === "commercial" ? rooms && counted(rooms, "sala", "salas") : bedrooms && counted(bedrooms, "quarto", "quartos");
  return [area, spaces, parking_spaces && counted(parking_spaces, "vaga", "vagas")].filter(Boolean).join(" · ");
}

// The rule of `automatic_title` in backend/crates/properties/src/enterprise/entities/property.rs. Change both together.
export function automaticTitle(category: Category, bedrooms: number | null | undefined, district: string) {
  const rooms = bedrooms ? ` de ${counted(bedrooms, "quarto", "quartos")}` : "";
  return `${categoryLabels[category]}${rooms}, ${district}`;
}
