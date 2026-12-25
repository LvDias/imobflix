import { feeCents, parsePercentage } from "@/features/customers/shared/schemas/fee";

const whole = 1_000_000;

// In the unit of parsePercentage, with a sign: -1% is -10_000.
export function parseAdjustment(text: string) {
  const [, sign, rest = ""] = /^([-−+]?)\s*(.*)$/.exec(text.trim()) ?? [];
  const share = parsePercentage(rest);
  return share && sign && sign !== "+" ? -share : share;
}

// Only to show: the API calculates it again. Rounded to the cent, half up.
export function adjustedRent(rentCents: number, share: number) {
  return share > -whole ? feeCents(whole + share, rentCents) : undefined;
}

// 29 February goes to the last day of the next one.
export function oneYearAfter(day: string) {
  const [year, month, date] = day.split("-");
  return `${Number(year) + 1}-${month}-${month === "02" && date === "29" ? "28" : date}`;
}
