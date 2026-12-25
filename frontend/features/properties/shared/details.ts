import type { z } from "zod";
import { formatNumber } from "./format";
import type { NewProperty, Property } from "./api/use-properties";
import { areaUnitOf, hasField, type CategoryField } from "./fields";
import type { Category } from "./options";

// One field per unit: "450 m²" typed for a lot must not come back as "450 hectares".
export const totalAreaFields = { square_meter: "total_area_m2", hectare: "total_area_ha" } as const;
export const totalAreaField = (category: Category) => totalAreaFields[areaUnitOf(category)];

export const countLabels = {
  bedrooms: "Quartos",
  suites: "Suítes",
  bathrooms: "Banheiros",
  rooms: "Salas",
  floors: "Andares",
  parking_spaces: "Vagas",
  floor: "Andar",
  built_in: "Ano de construção",
};
export const choiceLabels = { private_bathroom: "Banheiro privativo", furnished: "Mobiliado" };

export type CountField = keyof typeof countLabels;
export type ChoiceField = keyof typeof choiceLabels;
export type AreaField = "private_area" | (typeof totalAreaFields)[keyof typeof totalAreaFields];
export type Details = Record<CountField | ChoiceField | AreaField, string>;

export const emptyDetails: Details = {
  private_area: "",
  total_area_m2: "",
  total_area_ha: "",
  bedrooms: "",
  suites: "",
  bathrooms: "",
  rooms: "",
  floors: "",
  parking_spaces: "",
  floor: "",
  built_in: "",
  private_bathroom: "",
  furnished: "",
};

const countFields = Object.keys(countLabels) as CountField[];
const choiceFields = Object.keys(choiceLabels) as ChoiceField[];

export const fromChoice = (choice: string) => (choice === "" ? null : choice === "yes");
export const toChoice = (value: boolean | null | undefined) => (typeof value === "boolean" ? (value ? "yes" : "no") : "");

export function parseArea(text: string, decimals: number) {
  const typed = text.replace(/\s/g, "");
  const [, whole, fraction = ""] = /^(\d+|[1-9]\d{0,2}(?:\.\d{3})+)(?:,(\d+))?$/.exec(typed) ?? [];
  if (!whole || fraction.length > decimals) return undefined;
  const area = whole.replaceAll(".", "") + (fraction && `.${fraction}`);
  return Number(area) > 0 ? area : undefined;
}

const decimalsOf = (field: AreaField) => (field === "total_area_ha" ? 4 : 2);

type Detailed = Pick<Property, "total_area_unit"> &
  Partial<Pick<Property, CountField | ChoiceField | "private_area" | "total_area">>;

export function toDetails(property: Detailed): Details {
  const count = (field: CountField) => [field, property[field] === null ? "" : String(property[field] ?? "")];
  return {
    ...emptyDetails,
    ...Object.fromEntries(countFields.map(count)),
    ...Object.fromEntries(choiceFields.map((field) => [field, toChoice(property[field])])),
    private_area: property.private_area ? formatNumber(property.private_area) : "",
    [totalAreaFields[property.total_area_unit]]: property.total_area ? formatNumber(property.total_area) : "",
  };
}

const shownAreas = (category: Category): AreaField[] => [
  ...(hasField(category, "private_area") ? (["private_area"] as const) : []),
  totalAreaField(category),
];

type Report = (field: keyof Details, message: string) => void;

export const reportTo =
  (context: z.RefinementCtx): Report =>
  (field, message) =>
    context.addIssue({ code: "custom", path: [field], message });

// Only what the category has is checked: what was typed for another one stays in the form, hidden.
export function checkDetails(details: Details, category: Category, report: Report) {
  for (const field of shownAreas(category)) {
    if (details[field].trim() && !parseArea(details[field], decimalsOf(field))) report(field, "Informe a área, como 82,5.");
  }
  for (const field of countFields.filter((name) => hasField(category, name))) {
    const typed = details[field].trim();
    if (!typed) continue;
    if (field === "built_in" && !/^\d{4}$/.test(typed)) report(field, "Informe o ano com 4 números.");
    // The street can be above the entrance: the API takes floors from -9 on.
    else if (!(field === "floor" ? /^-?\d{1,4}$/ : /^\d{1,4}$/).test(typed)) report(field, "Use um número inteiro.");
  }
  const { bedrooms, suites } = details;
  if (hasField(category, "suites") && bedrooms.trim() && Number(suites) > Number(bedrooms)) {
    report("suites", "As suítes não podem passar do número de quartos.");
  }
}

type DetailsBody = Pick<NewProperty, CountField | ChoiceField | "private_area" | "total_area">;

export function toDetailsBody(details: Details, category: Category): DetailsBody {
  const fits = (field: CategoryField) => hasField(category, field);
  const total = totalAreaField(category);
  return {
    ...Object.fromEntries(
      countFields.filter(fits).map((field) => [field, details[field].trim() ? Number(details[field]) : null]),
    ),
    ...Object.fromEntries(choiceFields.filter(fits).map((field) => [field, fromChoice(details[field])])),
    ...(fits("private_area") && { private_area: parseArea(details.private_area, 2) ?? null }),
    total_area: parseArea(details[total], decimalsOf(total)) ?? null,
  };
}
