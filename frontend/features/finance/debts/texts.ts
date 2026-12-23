import { formatMoney } from "@/components/shared/money";
import { monthName } from "../shared/periods";
import type { CardDebtList, Payoff, Simulation } from "./api/debts";
import type { Asset } from "./api/net-worth";

export const neverPaidOff = "Não quita com o pagamento atual.";

export const shownRate = (rate: string) => `${rate.replace(".", ",")}%`;
export const monthsText = (months: number) => `${months} ${months === 1 ? "mês" : "meses"}`;
export const endText = ({ year, month }: Payoff) => `${monthName(month)} de ${year}`;

export function currentPlanText({ total }: CardDebtList["plan"]) {
  if (!total) return "Uma das dívidas não quita com o pagamento atual.";
  return `No ritmo atual, você quita tudo em ${monthsText(total.months)} e paga R$ ${formatMoney(total.interest)} de juros.`;
}

export function simulationText(extra: number, { with_extra: { total }, without_extra, saving }: Simulation) {
  const extraText = `R$ ${formatMoney(extra)} a mais por mês`;
  if (!total) return `Mesmo pagando ${extraText}, uma das dívidas não quita.`;
  const months = monthsText(total.months);
  const start = `Pagando ${extraText}, você quita`;
  if (!without_extra.total || !saving) {
    return `${start} em ${months} e paga R$ ${formatMoney(total.interest)} de juros. Sem o extra, uma das dívidas não quita.`;
  }
  const term = saving.months > 0 ? `em ${months} em vez de ${without_extra.total.months}` : `no mesmo prazo (${months})`;
  const saved = saving.interest > 0 ? ` e economiza R$ ${formatMoney(saving.interest)} em juros.` : ". Os juros não mudam.";
  return `${start} ${term}${saved}`;
}

export const assetKinds: Record<Asset["kind"], string> = {
  property: "Imóvel",
  vehicle: "Veículo",
  equipment: "Equipamento",
  other: "Outro",
};
