import { formatMoney } from "@/components/shared/money";
import { shownDate } from "./periods";

export const minInstallments = 2;
export const maxInstallments = 120;

export function readInstallments(text: string, least = minInstallments) {
  const count = /^\d{1,3}$/.test(text.trim()) ? Number(text) : 0;
  return count >= least && count <= maxInstallments ? count : undefined;
}

export const isTooLow = (total: number, count: number) => total < count;
export const tooLowText = (count: number) => `O valor é baixo demais para ${count} parcelas.`;

export function dateOfInstallment(first: string, index: number) {
  const [year, month, day] = first.split("-").map(Number);
  const lastDay = new Date(Date.UTC(year, month + index, 0)).getUTCDate();
  return new Date(Date.UTC(year, month - 1 + index, Math.min(day, lastDay))).toISOString().slice(0, 10);
}

export function installmentsText(total: number, count: number, first: string) {
  if (isTooLow(total, count)) return tooLowText(count);
  const part = Math.floor(total / count);
  const firstPart = part + (total % count);
  const others = count === 2 ? "a outra de" : "as outras de";
  const amounts =
    firstPart === part
      ? `${count} parcelas de R$\u00a0${formatMoney(part)}.`
      : `${count} parcelas: a 1ª de R$\u00a0${formatMoney(firstPart)} e ${others} R$\u00a0${formatMoney(part)}.`;
  return `${amounts} De ${shownDate(first)} a ${shownDate(dateOfInstallment(first, count - 1))}.`;
}
