import { cn } from "cn";
import { Money } from "@/components/shared/money-text";
import { entryGroups } from "../../shared/amounts";
import type { Entry } from "../api/invoices";

export const installmentText = ({ installment }: Entry) =>
  installment ? `${installment.number} de ${installment.count}` : undefined;

export function EntryAmount({ entry: { amount, group, status } }: { entry: Entry }) {
  return (
    <Money cents={amount} sign={entryGroups[group].sign} className={cn(status === "cancelled" && "line-through")} />
  );
}
