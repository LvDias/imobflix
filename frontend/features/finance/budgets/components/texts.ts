import { periodLabel } from "../../shared/periods";
import type { Month, ReserveTarget } from "../api/budgets";

export const monthLabel = (month: Month) => periodLabel({ ...month, wholeYear: false });

export function validityText(month: Month, nextChange?: string | null) {
  const from = `Vale a partir de ${monthLabel(month)}`;
  if (!nextChange) return `${from}, até você mudar. Os meses anteriores não mudam.`;
  const [year, next] = nextChange.split("-").map(Number);
  return `${from}. Já existe uma mudança em ${monthLabel({ year, month: next })}, e ela continua valendo. Os meses anteriores não mudam.`;
}

export const percentageText = (percentage: string) =>
  `${Number(percentage).toLocaleString("pt-BR", { minimumFractionDigits: 1 })}%`;

export const monthCount = (months: number) => `${months} ${months === 1 ? "mês" : "meses"}`;

export function coveredText(covered: string) {
  const months = Number(covered);
  const whole = Math.trunc(months);
  if (months === 0) return "Hoje cobre menos de meio mês";
  if (whole === 0) return "Hoje cobre meio mês";
  return `Hoje cobre ${monthCount(whole)}${months > whole ? " e meio" : ""}`;
}

export function averageMonthsText({ complete_months: months }: ReserveTarget) {
  if (months === 12) return "dos últimos 12 meses completos";
  return months === 1 ? "do único mês completo deste livro" : `dos ${months} meses completos deste livro`;
}
