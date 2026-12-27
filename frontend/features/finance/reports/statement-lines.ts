import type { MoneySign } from "@/components/shared/money-text";
import { entryGroups, type EntryGroup } from "@/features/finance/shared/amounts";
import type { Statement, Totals } from "./api/use-reports";

export type StatementLine = { key: keyof Statement; label: string; sign?: MoneySign; groups?: EntryGroup[] };

const group = (key: EntryGroup): StatementLine => ({
  key,
  label: entryGroups[key].plural,
  sign: entryGroups[key].sign,
  groups: [key],
});

export const detailLines: StatementLine[] = [
  group("income"),
  group("expense"),
  { key: "result", label: "Resultado", groups: ["income", "expense"] },
  group("investment"),
  group("redemption"),
  group("contribution"),
  group("withdrawal"),
];

export const cashFlowColumns: StatementLine[] = [
  { key: "balance", label: "Saldo do mês" },
  { key: "accumulated", label: "Acumulado" },
  ...detailLines,
];

export const totalAndSettled = ({ counted, settled }: Totals) => ({ total: counted, settled });
