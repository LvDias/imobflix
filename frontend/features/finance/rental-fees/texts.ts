import { formatMoney } from "@/components/shared/money";
import { monthName } from "../shared/periods";
import type { RentalFee } from "./api/rental-fees";

export const alreadyThere = "Marcada como já lançada.";

// Without a kind, its record was removed with the rental.
export const feeTitle = ({ kind }: RentalFee) =>
  kind === "brokerage" ? "Comissão da locação" : kind ? "Taxa de administração" : "Taxa da locação";

export function feePlace({ property_code, month }: RentalFee) {
  if (!property_code || !month) return "Locação removida";
  const [year, number] = month.split("-");
  return `${property_code} · ${monthName(Number(number))} de ${year}`;
}

export const feeName = (fee: RentalFee) => `${feeTitle(fee)}, ${feePlace(fee)}`;

const reais = (cents: number) => `R$\u00a0${formatMoney(cents)}`;

export function changeText({ amount, confirmed_amount }: RentalFee) {
  const before = confirmed_amount ?? 0;
  const difference = amount - before;
  return `Você confirmou ${reais(before)} e agora é ${reais(amount)}. Diferença: ${difference < 0 ? "−" : "+"}\u00a0${reais(Math.abs(difference))}.`;
}
