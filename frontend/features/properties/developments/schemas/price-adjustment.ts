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

// By field: what it had before the first adjustment, and what the last one wrote.
export type Adjusted = Record<string, { first: string; last: string }>;
export const adjustedKey = ({ planId, field }: Pick<FieldChange, "planId" | "field">) => `${planId}.${field}`;

export function withChanges(adjusted: Adjusted, changes: FieldChange[]): Adjusted {
  const added = changes.map((change) => {
    const earlier = adjusted[adjustedKey(change)];
    return [adjustedKey(change), { first: earlier?.last === change.from ? earlier.first : change.from, last: change.to }];
  });
  return { ...adjusted, ...Object.fromEntries(added) };
}

/**
 * Without the adjustments: what was typed over one stays. `planIds` are the ones whose price went back,
 * and `isAny` says whether any amount did, also a down payment or an installment alone.
 */
export function beforeAdjusting(prices: PriceListValues["prices"], adjusted: Adjusted) {
  const planIds: string[] = [];
  let isAny = false;
  const back = Object.entries(prices).map(([planId, values]) => {
    const fields = priceFields.map((field) => {
      const entry = adjusted[adjustedKey({ planId, field })];
      if (entry?.last !== values[field]) return [field, values[field]];
      isAny = true;
      if (field === "price") planIds.push(planId);
      return [field, entry.first];
    });
    return [planId, { ...values, ...Object.fromEntries(fields) }];
  });
  return { prices: Object.fromEntries(back) as PriceListValues["prices"], planIds, isAny };
}

export function adjustmentChanges(prices: PriceListValues["prices"], planIds: string[], share: number, withTerms: boolean) {
  return planIds.flatMap((planId): FieldChange[] => {
    const now = prices[planId];
    const next = adjustedPrice(now, share, withTerms);
    return priceFields.flatMap((field) =>
      now[field] === next[field] ? [] : [{ planId, field, from: now[field], to: next[field] }],
    );
  });
}
