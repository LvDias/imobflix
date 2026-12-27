import { csvOfRows } from "@/lib/formula/csv";
import { entryGroups, signedCents } from "../shared/amounts";
import type { Entry } from "../shared/api/entry-invoice";
import { shownDate } from "../shared/periods";
import { entryStatuses } from "../shared/statuses";
import { methods } from "./options";

const text = (name: string) => ({ name, unit: "text" as const });
const money = (name: string) => ({ name, unit: "money" as const });
const columns = [
  text("Data"),
  text("Descrição"),
  text("Grupo"),
  text("Categoria"),
  text("Subcategoria"),
  text("Forma"),
  text("Conta ou cartão"),
  text("Situação"),
  money("Valor"),
  money("Valor cancelado"),
  text("Observação"),
];

/** A cancelled amount has its own column: the sum of "Valor" is the one of the screen. */
export function entriesFile(entries: Entry[], notes: string[]) {
  const rows = entries.map((entry) => {
    const amount = signedCents(entry.amount, entryGroups[entry.group].sign);
    const isCancelled = entry.status === "cancelled";
    return [
      shownDate(entry.date),
      entry.description,
      entryGroups[entry.group].label,
      entry.category.name,
      entry.subcategory?.name ?? null,
      methods.find(({ value }) => value === entry.payment_method)?.label ?? null,
      (entry.card ?? entry.account)?.name ?? null,
      entryStatuses[entry.status].label,
      isCancelled ? null : amount,
      isCancelled ? amount : null,
      entry.note ?? null,
    ];
  });
  return csvOfRows(columns, rows, notes);
}
