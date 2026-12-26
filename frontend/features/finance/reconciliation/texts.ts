import type { EntryGroup } from "../shared/amounts";
import { shownDate } from "../shared/periods";

const dayInMs = 86_400_000;

export function dayDifference(from: string, to: string) {
  const days = Math.round((Date.parse(to) - Date.parse(from)) / dayInMs);
  if (days === 0) return "no mesmo dia";
  const count = Math.abs(days);
  return `${count}\u00a0${count === 1 ? "dia" : "dias"} ${days > 0 ? "depois" : "antes"}`;
}

export const oneOf: Record<EntryGroup, string> = {
  income: "uma receita",
  expense: "um gasto",
  investment: "um investimento",
  redemption: "um resgate",
  contribution: "um aporte",
  withdrawal: "uma retirada",
};

export const unpairedText = ({ date }: { date: string }) => `o par do lançamento de ${shownDate(date)} foi desfeito`;
