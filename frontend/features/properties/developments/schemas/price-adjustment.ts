import { formatMoney, parseMoney } from "@/components/shared/money";
import { parseAdjustment, percentageOf, wholePercentage } from "@/components/shared/percentage";
import { priceFields, type PriceListValues, type PriceValues } from "./price-list";

export function adjustmentProblem(text: string) {
  const share = parseAdjustment(text);
  if (share === undefined) return "Use até 4 casas decimais, como 4,82.";
  if (share === 0) return "Com 0%, os preços não mudam.";
  if (share <= -wholePercentage) return "A redução precisa ser menor que 100%.";
  if (share > wholePercentage) return "O reajuste vai até 100%.";
}

/** What has no price, or a text that is not an amount, stays as it is. */
export function adjustedPrice(values: PriceValues, share: number, withTerms: boolean): PriceValues {
  const adjusted = (withTerms ? priceFields : (["price"] as const)).map((field) => {
    const cents = parseMoney(values[field]);
    return [field, cents === undefined ? values[field] : formatMoney(percentageOf(wholePercentage + share, cents))];
  });
  return { ...values, ...Object.fromEntries(adjusted) };
}

export type FieldChange = { planId: string; field: (typeof priceFields)[number]; from: string; to: string };

export function adjustmentChanges(prices: PriceListValues["prices"], planIds: string[], share: number, withTerms: boolean) {
  return planIds.flatMap((planId): FieldChange[] => {
    const now = prices[planId];
    const next = adjustedPrice(now, share, withTerms);
    return priceFields.flatMap((field) =>
      now[field] === next[field] ? [] : [{ planId, field, from: now[field], to: next[field] }],
    );
  });
}
