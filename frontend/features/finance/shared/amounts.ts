import {
  ArrowDownLeft,
  ArrowUpRight,
  ChartNoAxesColumnIncreasing,
  HandCoins,
  LogOut,
  Undo2,
  type LucideIcon,
} from "lucide-react";
import type { MoneySign } from "@/components/shared/money-text";

export type EntryGroup = "income" | "expense" | "investment" | "redemption" | "contribution" | "withdrawal";

export const entryGroups: Record<EntryGroup, { label: string; plural: string; sign: MoneySign; icon: LucideIcon }> = {
  income: { label: "Receita", plural: "Receitas", sign: "+", icon: ArrowDownLeft },
  expense: { label: "Gasto", plural: "Gastos", sign: "−", icon: ArrowUpRight },
  investment: { label: "Investimento", plural: "Investimentos", sign: "−", icon: ChartNoAxesColumnIncreasing },
  redemption: { label: "Resgate", plural: "Resgates", sign: "+", icon: Undo2 },
  contribution: { label: "Aporte", plural: "Aportes", sign: "+", icon: HandCoins },
  withdrawal: { label: "Retirada", plural: "Retiradas", sign: "−", icon: LogOut },
};

export function formatShare(partCents: number, wholeCents: number) {
  const tenths = Math.trunc((partCents * 1000) / wholeCents);
  return `${(tenths / 10).toLocaleString("pt-BR", { minimumFractionDigits: 1 })}%`;
}

const shortNumber = new Intl.NumberFormat("pt-BR", { notation: "compact", maximumFractionDigits: 2 });

export function formatShortMoney(cents: number) {
  return `${cents < 0 ? "−" : ""}R$ ${shortNumber.format(Math.abs(cents) / 100)}`.replace(/\s/g, " ");
}
