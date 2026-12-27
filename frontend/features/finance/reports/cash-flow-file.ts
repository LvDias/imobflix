import { signedCents } from "@/features/finance/shared/amounts";
import { capitalize, monthName } from "@/features/finance/shared/periods";
import { csvOfRows } from "@/lib/formula/csv";
import type { CashFlow, Statement, Totals } from "./api/use-reports";
import { cashFlowColumns } from "./statement-lines";

/** The table of the year, with the numbers and the signs of the screen. */
export function cashFlowFile({ opening_balance, months, year }: CashFlow, part: keyof Totals, book: string) {
  const cells = (statement: Statement) => cashFlowColumns.map(({ key, sign }) => signedCents(statement[key][part], sign));
  return csvOfRows(
    [{ name: "Mês", unit: "text" }, ...cashFlowColumns.map(({ label }) => ({ name: label, unit: "money" as const }))],
    [
      ["Saldo inicial", ...cashFlowColumns.map(({ key }) => (key === "accumulated" ? opening_balance.amount[part] : null))],
      ...months.map(({ month, statement }) => [capitalize(monthName(month)), ...cells(statement)]),
      ["Total do ano", ...cells(year)],
    ],
    [
      `Período: ${opening_balance.year}.`,
      part === "settled" ? "Só o efetivado." : "Total, com o efetivado e o que está aguardando.",
      `Livro: ${book}`,
    ],
  );
}
