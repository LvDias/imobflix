import { z } from "zod";
import { invalidMoney, parseMoney } from "@/components/shared/money";
import { isState, notAState } from "@/lib/states";
import type { NewProperty } from "../../shared/api/use-properties";
import { checkDetails, emptyDetails, reportTo, toDetailsBody, type Details } from "../../shared/details";
import { hasRent, hasSale, type Category, type Purpose } from "../../shared/options";
import { tooLong } from "../../shared/text";

export type NewPropertyValues = Details & {
  // Only an agency asks it. Undefined in an individual account, whose API refuses it.
  belongs_to?: NonNullable<NewProperty["belongs_to"]> | "";
  purpose: Purpose | "";
  category: Category | "";
  state: string;
  city: string;
  district: string;
  sale_price: string;
  rent: string;
};

export const emptyProperty: NewPropertyValues = {
  ...emptyDetails,
  purpose: "",
  category: "",
  state: "",
  city: "",
  district: "",
  sale_price: "",
  rent: "",
};

export const newPropertySchema = z.custom<NewPropertyValues>().superRefine((values, context) => {
  const { belongs_to, purpose, category, state, city, district } = values;
  const report = (field: keyof NewPropertyValues, message: string | undefined) => {
    if (message) context.addIssue({ code: "custom", path: [field], message });
  };
  if (belongs_to === "") report("belongs_to", "Escolha para quem foi a autorização.");
  if (!purpose) report("purpose", "Escolha a finalidade.");
  if (!category) report("category", "Escolha a categoria.");
  if (!state) report("state", "Escolha o estado.");
  else if (!isState(state)) report("state", notAState);
  report("city", city.trim() ? tooLong(city, 120) : "Informe a cidade.");
  report("district", district.trim() ? tooLong(district, 120) : "Informe o bairro.");
  for (const [field, applies] of [
    ["sale_price", purpose && hasSale(purpose)],
    ["rent", purpose && hasRent(purpose)],
  ] as const) {
    if (applies && values[field].trim() && !parseMoney(values[field])) report(field, invalidMoney);
  }
  if (category) checkDetails(values, category, reportTo(context));
});

export function toNewProperty(values: NewPropertyValues, action_id: string): NewProperty | undefined {
  const { belongs_to, purpose, category, state, city, district, sale_price, rent } = values;
  if (!purpose || !category) return undefined;
  const details = Object.entries(toDetailsBody(values, category)).filter(([, value]) => value !== null);
  return {
    action_id,
    ...(belongs_to && { belongs_to }),
    purpose,
    category,
    state,
    city: city.trim(),
    district: district.trim(),
    ...(hasSale(purpose) && { sale_price_cents: parseMoney(sale_price) ?? null }),
    ...(hasRent(purpose) && { rent_cents: parseMoney(rent) ?? null }),
    ...Object.fromEntries(details),
  };
}
