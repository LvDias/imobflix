import { formatMoney } from "@/components/shared/money";
import type { Property } from "./api/use-properties";
import { automaticTitle, counted, formatArea, formatPlace } from "./format";
import { familyOf, privateAreaLabel, totalAreaLabel } from "./fields";
import { hasRent, hasSale } from "./options";

// The whole list of what a customer may read. Nothing that a person writes freely, and nothing that finds the door:
// a new field of the property stays out until somebody adds it here and to the spec.
export type SentFields = Pick<
  Property,
  | "bedrooms"
  | "category"
  | "city"
  | "code"
  | "condominium_fee_cents"
  | "district"
  | "parking_spaces"
  | "private_area"
  | "purpose"
  | "rent_cents"
  | "rooms"
  | "sale_price_cents"
  | "suites"
  | "total_area"
  | "total_area_unit"
>;

// `signature`: who sends it, with the CRECI.
export function textToSend(property: SentFields, signature: string) {
  const { category, private_area, purpose, total_area, total_area_unit } = property;
  const count = (value: number | null | undefined, one: string, many: string) => value && counted(value, one, many);
  const money = (label: string, cents: number | null | undefined, period = "") =>
    typeof cents === "number" && `${label}: R$ ${formatMoney(cents)}${period}`;
  const area = !["land", "rural"].includes(familyOf(category))
    ? private_area && `${privateAreaLabel(category)}: ${formatArea(private_area, "square_meter")}`
    : total_area && `${totalAreaLabel(category)}: ${formatArea(total_area, total_area_unit)}`;
  const counts = [
    count(property.suites, "suíte", "suítes"),
    count(property.rooms, "sala", "salas"),
    count(property.parking_spaces, "vaga", "vagas"),
  ];
  return [
    automaticTitle(category, property.bedrooms, formatPlace(property)),
    counts.filter(Boolean).join(", "),
    area,
    hasSale(purpose) && money("Venda", property.sale_price_cents),
    hasRent(purpose) && money("Aluguel", property.rent_cents, " por mês"),
    money("Condomínio", property.condominium_fee_cents, " por mês"),
    `Código ${property.code}`,
    signature,
  ]
    .filter(Boolean)
    .map((line) => `${line}.`)
    .join("\n");
}
