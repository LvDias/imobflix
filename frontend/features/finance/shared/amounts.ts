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

export const entryGroups: Record<EntryGroup, { slug: string; label: string; plural: string; sign: MoneySign; icon: LucideIcon }> = {
  income: { slug: "receita", label: "Receita", plural: "Receitas", sign: "+", icon: ArrowDownLeft },
  expense: { slug: "gasto", label: "Gasto", plural: "Gastos", sign: "−", icon: ArrowUpRight },
  investment: { slug: "investimento", label: "Investimento", plural: "Investimentos", sign: "−", icon: ChartNoAxesColumnIncreasing },
  redemption: { slug: "resgate", label: "Resgate", plural: "Resgates", sign: "+", icon: Undo2 },
  contribution: { slug: "aporte", label: "Aporte", plural: "Aportes", sign: "+", icon: HandCoins },
  withdrawal: { slug: "retirada", label: "Retirada", plural: "Retiradas", sign: "−", icon: LogOut },
};

export const signedCents = (cents: number, sign?: MoneySign) => (sign === "−" ? -cents : cents);

export function formatShare(partCents: number, wholeCents: number) {
  const tenths = Math.trunc((partCents * 1000) / wholeCents);
  return `${(tenths / 10).toLocaleString("pt-BR", { minimumFractionDigits: 1 })}%`;
}

const shortNumber = new Intl.NumberFormat("pt-BR", { notation: "compact", maximumFractionDigits: 2 });

export function formatShortMoney(cents: number) {
  return `${cents < 0 ? "−" : ""}R$ ${shortNumber.format(Math.abs(cents) / 100)}`.replace(/\s/g, " ");
}
