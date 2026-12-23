import { businessDate, isValidDate } from "@/components/shared/business-date";
import type { Entry } from "./api/entry-invoice";
import type { Catalog } from "./api/use-catalog";

export const statusOn = (date: string, chosen: Entry["status"] | ""): Entry["status"] =>
  chosen || (isValidDate(date) && date > businessDate() ? "pending" : "settled");

export const subcategoriesOf = (catalog: Catalog, category: string) =>
  catalog.subcategories.filter((subcategory) => !subcategory.category || subcategory.category === category);

export function withCurrent<Record extends { id: string; name: string }>(
  records: Record[],
  current: { id: string; name: string } | null | undefined,
) {
  return !current || records.some(({ id }) => id === current.id) ? records : [...records, current];
}
