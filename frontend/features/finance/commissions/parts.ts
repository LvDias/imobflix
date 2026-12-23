import { formatMoney, parseMoney } from "@/components/shared/money";
import { dateOfInstallment } from "../shared/installments";

export type PartInput = { date: string; amount: string };

export function equalParts(total: number, count: number, first: string): PartInput[] {
  const amount = Math.floor(total / count);
  return Array.from({ length: count }, (_, index) => ({
    date: dateOfInstallment(first, index),
    amount: formatMoney(index === 0 ? amount + (total % count) : amount),
  }));
}

export function sumOfParts(parts: PartInput[]) {
  return parts.reduce<number | undefined>((sum, { amount }) => {
    const cents = parseMoney(amount);
    return sum === undefined || cents === undefined ? undefined : sum + cents;
  }, 0);
}

export function sumText(sum: number, total: number | undefined) {
  const text = `Soma das parcelas: R$\u00a0${formatMoney(sum)}.`;
  if (!total || sum === total) return text;
  const difference = `R$\u00a0${formatMoney(Math.abs(total - sum))}.`;
  return `${text} ${sum < total ? "Faltam" : "Passou"} ${difference}`;
}
