import { formatMoney } from "@/components/shared/money";
import type { Numbers } from "./api/use-dashboard";

export type Unit = NonNullable<Numbers["unit"]>;

export const noAccess = "Você não tem mais acesso a estes dados.";
export const failed = "Não foi possível ler estes dados.";
export const partial = "Não cobre todos os livros.";

const monthName = (day: string) =>
  new Intl.DateTimeFormat("pt-BR", { month: "long", timeZone: "UTC" }).format(new Date(`${day.slice(0, 7)}-01`));

/** "dezembro de 2026" for one month, "2026" for the year, "agora" for what has no period. */
export function periodText({ from, to }: Pick<Numbers, "from" | "to">) {
  if (!from || !to) return "agora";
  const year = from.slice(0, 4);
  return from.slice(0, 7) === to.slice(0, 7) ? `${monthName(from)} de ${year}` : year;
}

export function monthBefore(day: string) {
  const date = new Date(`${day.slice(0, 7)}-01`);
  date.setUTCMonth(date.getUTCMonth() - 1);
  return monthName(date.toISOString());
}

/** For the sentence of a chart. On the screen, `Amount` draws it. */
export const spoken = (value: number, unit: Unit) =>
  unit === "cents" ? `${value < 0 ? "menos " : ""}R$ ${formatMoney(Math.abs(value))}` : value.toLocaleString("pt-BR");

/** Cut and not rounded, as in Financeiro. */
export const share = (part: number, whole: number) =>
  `${(Math.trunc((part * 1000) / whole) / 10).toLocaleString("pt-BR", { minimumFractionDigits: 1 })}%`;
