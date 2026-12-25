import { z } from "zod";
import { invalidDate, isValidDate } from "@/components/shared/business-date";
import { invalidMoney, parseMoney } from "@/components/shared/money";
import { formatDay } from "@/features/customers/shared/components/dates";
import { feeCents, formatPercentage, parsePercentage } from "@/features/customers/shared/schemas/fee";
import type { Rental, RentAdjustment } from "../api/use-rentals";

const whole = 1_000_000;

// In the unit of parsePercentage, with a sign: -1% is -10_000.
export function parseAdjustment(text: string) {
  const [, sign, rest = ""] = /^([-−+]?)\s*(.*)$/.exec(text.trim()) ?? [];
  const share = parsePercentage(rest);
  return share && sign && sign !== "+" ? -share : share;
}

// The limits and the texts of the API.
function adjustmentProblem(share: number | undefined) {
  if (share === undefined) return "Use até 4 casas decimais, como 4,82.";
  if (share === 0) return "Com 0%, o aluguel não muda.";
  if (share <= -whole) return "A redução precisa ser menor que 100%.";
  if (share > whole) return "O reajuste vai até 100%.";
}

// Only to show: the API calculates it again. Rounded to the cent, half up.
export function adjustedRent(rentCents: number, share: number | undefined) {
  return share === undefined || adjustmentProblem(share) ? undefined : feeCents(whole + share, rentCents);
}

// 29 February goes to the last day of the next one.
export function oneYearAfter(day: string) {
  const [year, month, date] = day.split("-");
  return `${Number(year) + 1}-${month}-${month === "02" && date === "29" ? "28" : date}`;
}

export type AdjustmentValues = {
  way: "percentage" | "agreed" | "";
  percentage: string;
  agreed_rent_cents: string;
  starts_on: string;
  next_adjustment_on: string;
  confirms_lower_rent: boolean;
  confirms_early_adjustment: boolean;
};

export const newAdjustment: AdjustmentValues = {
  way: "",
  percentage: "",
  agreed_rent_cents: "",
  starts_on: "",
  next_adjustment_on: "",
  confirms_lower_rent: false,
  confirms_early_adjustment: false,
};

// The last rent agreed, which may only start later.
const rentBefore = ({ last_adjustment, rent_cents }: Rental) => last_adjustment?.new_rent_cents ?? rent_cents;

export function adjustmentOf(rental: Rental, { way, percentage, agreed_rent_cents, starts_on }: AdjustmentValues) {
  const from = rentBefore(rental);
  const to = way === "percentage" ? adjustedRent(from, parseAdjustment(percentage)) : parseMoney(agreed_rent_cents);
  const countedFrom = rental.last_adjustment?.starts_on ?? rental.starts_on;
  return {
    from,
    to: way ? to : undefined,
    isLower: Boolean(way && to !== undefined && to < from),
    // An agreed rent is accepted at any time.
    isEarly: way === "percentage" && isValidDate(starts_on) && starts_on < oneYearAfter(countedFrom),
  };
}

export const adjustmentSchema = (rental: Rental) =>
  z.custom<AdjustmentValues>().superRefine((values, context) => {
    const refuse = (field: keyof AdjustmentValues, message: string) =>
      context.addIssue({ code: "custom", path: [field], message });
    const { way, starts_on, next_adjustment_on } = values;
    const last = rental.last_adjustment?.starts_on;
    if (!way) refuse("way", "Escolha como foi combinado.");
    const problem = way === "percentage" && adjustmentProblem(parseAdjustment(values.percentage));
    if (problem) refuse("percentage", problem);
    if (way === "agreed" && !parseMoney(values.agreed_rent_cents)) refuse("agreed_rent_cents", invalidMoney);
    if (!isValidDate(starts_on)) refuse("starts_on", invalidDate);
    else if (last && starts_on <= last) refuse("starts_on", `Informe um dia depois do último reajuste, ${formatDay(last)}.`);
    else if (starts_on < rental.starts_on) refuse("starts_on", "O reajuste não pode começar antes da locação.");
    if (next_adjustment_on && !isValidDate(next_adjustment_on)) refuse("next_adjustment_on", invalidDate);
    const { isEarly, isLower } = adjustmentOf(rental, values);
    if (isLower && !values.confirms_lower_rent) refuse("confirms_lower_rent", "Confirme a redução.");
    if (isEarly && !values.confirms_early_adjustment) refuse("confirms_early_adjustment", "Confirme o reajuste antes de um ano.");
  });

export function toAdjustment(rental: Rental, values: AdjustmentValues): RentAdjustment {
  const isPercentage = values.way === "percentage";
  const share = parseAdjustment(values.percentage) ?? 0;
  return {
    version: rental.version,
    percentage: isPercentage ? `${share < 0 ? "-" : ""}${formatPercentage(Math.abs(share)).replace(",", ".")}` : null,
    agreed_rent_cents: isPercentage ? null : parseMoney(values.agreed_rent_cents),
    starts_on: values.starts_on,
    next_adjustment_on: values.next_adjustment_on || null,
    from_rent_cents: rentBefore(rental),
    confirms_lower_rent: values.confirms_lower_rent,
    confirms_early_adjustment: values.confirms_early_adjustment,
  };
}
