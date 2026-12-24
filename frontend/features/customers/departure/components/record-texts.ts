import { formatMoney } from "@/components/shared/money";
import { savedPercentage } from "@/features/customers/shared/schemas/fee";
import { formatDay } from "@/features/customers/shared/components/dates";
import type { components } from "@/lib/api/schema";
import type { SettledDeal } from "../api/use-record";

export const reasonErased =
  "O texto não foi guardado, porque os dados de um cliente deste negócio foram apagados.";

export function commissionText({ amount_cents, percentage }: components["schemas"]["CommissionValueDto"]) {
  if (typeof amount_cents === "number") return `R$ ${formatMoney(amount_cents)}`;
  return `${savedPercentage(percentage)}% dos honorários`;
}

export function commissionState({ commission }: Pick<SettledDeal, "commission">, who: string) {
  if (!commission) return "Comissão não combinada";
  const day = commission.answered_on ? ` em ${formatDay(commission.answered_on)}` : "";
  const state = !commission.answer
    ? "esperando resposta"
    : commission.answer === "accepted"
      ? `aceita${day}`
      : `${who} não concordou${day}`;
  return `${commissionText(commission.value)} · ${state}`;
}
