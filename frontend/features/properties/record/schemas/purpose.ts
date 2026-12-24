import { z } from "zod";
import type { Property } from "../../shared/api/use-properties";
import { countLabels, type CountField } from "../../shared/details";
import { areaUnitOf, hasField, privateAreaLabel, totalAreaLabel, type CategoryField } from "../../shared/fields";
import { hasRent, hasSale, type Category, type Purpose } from "../../shared/options";
import { tooLong } from "../../shared/text";

export type PurposeValues = { purpose: Purpose; category: Category; title: string; writes_title: boolean };

export const purposeSchema = z.custom<PurposeValues>().superRefine(({ title, writes_title }, context) => {
  const message = writes_title && tooLong(title, 200);
  if (message) context.addIssue({ code: "custom", path: ["title"], message });
});

const isFilled = (value: unknown) => value !== null && value !== undefined && !(Array.isArray(value) && value.length === 0);

const categoryLosses: Record<Exclude<CategoryField, "private_area">, string> = {
  ...(Object.fromEntries(Object.entries(countLabels).map(([field, label]) => [field, label.toLowerCase()])) as Record<
    CountField,
    string
  >),
  private_bathroom: "banheiro privativo",
  furnished: "mobiliado",
  condominium_name: "nome do condomínio",
};
const rentLosses = { rent_cents: "o aluguel", guarantees: "as garantias", available_from: "a data de disponibilidade" };
const saleLosses = {
  sale_price_cents: "o preço de venda",
  accepts_financing: "o financiamento",
  accepts_exchange: "a permuta",
};

const filled = <Field extends keyof Property>(property: Property, labels: Record<Field, string>) =>
  (Object.keys(labels) as Field[]).filter((field) => isFilled(property[field])).map((field) => labels[field]);

// What the property has and the new choice does not. The API checks again and has the last word.
export function lossesOf(property: Property, purpose: Purpose, category: Category) {
  const before = property.category;
  const leaves = (field: CategoryField) => !hasField(category, field) && isFilled(property[field]);
  const changesUnit = areaUnitOf(before) !== areaUnitOf(category) && isFilled(property.total_area);
  return [
    ...(leaves("private_area") ? [privateAreaLabel(before).toLowerCase()] : []),
    ...(changesUnit ? [totalAreaLabel(before).toLowerCase()] : []),
    ...(Object.keys(categoryLosses) as (keyof typeof categoryLosses)[]).filter(leaves).map((field) => categoryLosses[field]),
    ...(hasSale(purpose) ? [] : filled(property, saleLosses)),
    ...(hasRent(purpose) ? [] : filled(property, rentLosses)),
  ];
}
