import { formatMoney } from "@/components/shared/money";
import { savedPercentage } from "@/features/customers/shared/schemas/fee";
import type { components } from "@/lib/api/schema";

export const reasonErased =
  "O texto não foi guardado, porque os dados de um cliente deste negócio foram apagados.";

export function commissionText({ amount_cents, percentage }: components["schemas"]["CommissionValueDto"]) {
  if (typeof amount_cents === "number") return `R$ ${formatMoney(amount_cents)}`;
  return `${savedPercentage(percentage)}% dos honorários`;
}
