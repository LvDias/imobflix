import { formatDay } from "@/components/shared/business-date";
import { invoiceName, invoiceStatuses } from "@/components/shared/invoice";
import { formatMoney } from "@/components/shared/money";
import type { Numbers } from "./api/use-dashboard";
import { entryOf, type Card } from "./catalog";

export type Unit = NonNullable<Numbers["unit"]>;

export const noAccess = "Você não tem mais acesso a estes dados.";
export const creditCardGone = "Este cartão de crédito foi excluído ou você não tem mais acesso a ele.";
export const stageGone = "Esta etapa foi excluída ou você não tem mais acesso a ela.";
export const failed = "Não foi possível ler estes dados.";
export const partial = "Não cobre todos os livros.";

const monthName = (day: string) =>
  new Intl.DateTimeFormat("pt-BR", { month: "long", timeZone: "UTC" }).format(new Date(`${day.slice(0, 7)}-01`));

export const nameOf = (card: Card) =>
  card.title || (card.kind === "formula" ? "Fórmula" : (entryOf(card)?.title ?? "Cartão de uma versão mais nova"));

/** Of 2026-12: "dezembro de 2026". */
export const monthOfYear = (month: string) => `${monthName(month)} de ${month.slice(0, 4)}`;

type Period = Pick<Numbers, "from" | "to">;
const spans = ({ from, to }: Period) => Boolean(from && to && from.slice(0, 4) !== to.slice(0, 4));

/** "dezembro de 2026" for one month, "2026" for the year, "agora" for what is always of now. */
export function periodText({ from, to }: Period, { source }: Pick<Card, "source">) {
  if (!from || !to) return source === "lost_deals" || source === "customers" ? "desde o início" : "agora";
  const year = from.slice(0, 4);
  if (spans({ from, to })) return `${monthName(from)} de ${year} a ${monthName(to)} de ${to.slice(0, 4)}`;
  return from.slice(0, 7) === to.slice(0, 7) ? `${monthName(from)} de ${year}` : year;
}

/** The same, after "Nenhum gasto efetivado". */
export const inPeriod = (period: Period, card: Pick<Card, "source">) =>
  `${period.from ? (spans(period) ? "de " : "em ") : ""}${periodText(period, card)}`;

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

/** For the file of a credit card, which has only one number. */
export function creditCardNotes({ name, limit, invoice }: NonNullable<Numbers["credit_card"]>, { measures }: Pick<Card, "measures">) {
  const { status, closing_on, due_on } = invoice;
  return [
    `Cartão de crédito: ${name}`,
    measures?.[0] === "available"
      ? `Limite: ${spoken(limit, "cents")}.`
      : `F${invoiceName(invoice).slice(1)}${status ? `, ${invoiceStatuses[status].label.toLowerCase()}` : ""}. Fecha em ${formatDay(closing_on)} e vence em ${formatDay(due_on)}.`,
  ];
}

/** A month whose neighbours have no value: a line has nothing to join there, and would draw nothing. */
export function isAlone(rows: NonNullable<Numbers["rows"]>, place: number, column: number) {
  const has = (index: number) => typeof rows[index]?.values[column] === "number";
  return has(place) && !has(place - 1) && !has(place + 1);
}

/** For who hears a chart by month. */
export function highest({ rows, columns, unit }: { rows: NonNullable<Numbers["rows"]>; columns: Numbers["columns"]; unit: Unit }) {
  return columns
    .map(({ label }, index) => {
      const known = rows.flatMap((row) => (row.values[index] === null ? [] : [{ month: row.label, value: row.values[index] }]));
      if (known.length === 0) return `${label}: ainda sem valor.`;
      const best = known.reduce((top, each) => (each.value > top.value ? each : top));
      return `${label}: o maior mês foi ${best.month.toLowerCase()}, com ${spoken(best.value, unit)}.`;
    })
    .join(" ");
}
