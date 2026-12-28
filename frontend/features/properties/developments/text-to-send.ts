import { formatMoney } from "@/components/shared/money";
import { familyOf, privateAreaLabel, totalAreaLabel } from "../shared/fields";
import { automaticTitle, counted, formatArea, formatPlace } from "../shared/format";
import type { Development, FloorPlan } from "./api/use-developments";
import { worksLabels } from "./format";
import { hasPricesInForce } from "./prices-in-force";

// The whole list of what a customer may read: a new field stays out until somebody adds it here and to the spec.
export type SentDevelopment = Pick<
  Development,
  "city" | "district" | "name" | "next_price_list" | "price_list" | "registration_number" | "works"
>;
export type SentPlan = Pick<
  FloorPlan,
  | "bedrooms"
  | "category"
  | "parking_spaces"
  | "price"
  | "private_area"
  | "rooms"
  | "suites"
  | "total_area"
  | "total_area_unit"
>;

// `signature`: who sends it, with the CRECI. `day`: the one of the sending.
export function textToSend(development: SentDevelopment, plan: SentPlan, signature: string, day: string) {
  const { name, registration_number, works } = development;
  const { category, price, private_area, total_area, total_area_unit } = plan;
  const count = (value: number | null | undefined, one: string, many: string) => value && counted(value, one, many);
  const area = !["land", "rural"].includes(familyOf(category))
    ? private_area && `${privateAreaLabel(category)}: ${formatArea(private_area, "square_meter")}`
    : total_area && `${totalAreaLabel(category)}: ${formatArea(total_area, total_area_unit)}`;
  const counts = [
    count(plan.suites, "suíte", "suítes"),
    count(plan.rooms, "sala", "salas"),
    count(plan.parking_spaces, "vaga", "vagas"),
  ];
  return [
    automaticTitle(category, plan.bedrooms, `${name}, ${formatPlace(development)}`),
    counts.filter(Boolean).join(", "),
    area,
    works && worksLabels[works],
    // The prices of an expired list are still in the answer of the API.
    price && hasPricesInForce(development, day) && `Preço a confirmar com a construtora: R$ ${formatMoney(price.price_cents)}`,
    registration_number && `Registro do empreendimento: ${registration_number}`,
    signature,
  ]
    .filter(Boolean)
    // What a person typed may already end with one.
    .map((line) => String(line).replace(/[\s.]*$/, "."))
    .join("\n");
}
