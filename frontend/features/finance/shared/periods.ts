import { businessDate } from "@/components/shared/business-date";

export type PeriodKind = "month" | "month-or-year" | "year";
export type Period = { year: number; month: number; wholeYear: boolean };

export const wholeYear = "todos";
export const firstYear = 1900;
export const lastYear = 2199;

const monthNames = Array.from({ length: 12 }, (_, index) =>
  new Date(Date.UTC(2026, index, 1)).toLocaleDateString("pt-BR", { month: "long", timeZone: "UTC" }),
);

export const monthName = (month: number) => monthNames[month - 1];
export const capitalize = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

export const shownDate = (date: string) => date.split("-").reverse().join("/");

export function currentPeriod(kind: PeriodKind): Period {
  const [year, month] = businessDate().split("-").map(Number);
  return { year, month, wholeYear: kind === "year" };
}

export function readPeriod(kind: PeriodKind, ano: string | null, mes: string | null) {
  const today = currentPeriod(kind);
  const yearValid = ano === null || /^(19|2[01])\d{2}$/.test(ano);
  const allMonths = kind === "month-or-year" && mes === wholeYear;
  const monthValid = kind === "year" || allMonths || mes === null || /^(0?[1-9]|1[0-2])$/.test(mes);
  const period: Period = {
    year: yearValid && ano ? Number(ano) : today.year,
    month: monthValid && mes && mes !== wholeYear && kind !== "year" ? Number(mes) : today.month,
    wholeYear: kind === "year" || allMonths,
  };
  return { period, yearValid, monthValid };
}

export function movePeriod(period: Period, step: 1 | -1): Period {
  if (period.wholeYear) return { ...period, year: period.year + step };
  const index = period.year * 12 + period.month - 1 + step;
  return { ...period, year: Math.floor(index / 12), month: (index % 12) + 1 };
}

// Where else to look when a search finds nothing. January is alone in its year, so the last one comes too.
export function widerPeriods(period: Period): Period[] {
  const year = { ...period, wholeYear: true };
  const last = { ...year, year: period.year - 1 };
  const wider = period.wholeYear ? [last] : period.month === 1 ? [year, last] : [year];
  return wider.filter(({ year }) => year >= firstYear);
}

export function periodLabel({ year, month, wholeYear }: Period) {
  return wholeYear ? String(year) : `${monthName(month)} de ${year}`;
}
