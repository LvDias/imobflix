import { z } from "zod";
import { formatMoney, invalidMoney, parseMoney } from "@/components/shared/money";
import { divideHalfUp, formatPercentage, parsePercentage, percentageOf, wholePercentage } from "@/components/shared/percentage";
import type { components } from "@/lib/api/schema";

export { formatPercentage, parsePercentage };

type Schemas = components["schemas"];

const aboveValue = "Os honorários não podem passar do valor de venda.";

export const feeShape = {
  value: z.string(),
  fee_typed: z.custom<Schemas["TypedFeeDto"]>(),
  fee_amount_cents: z.string(),
  fee_percentage: z.string(),
};
export type FeeValues = { value: string; fee_typed: Schemas["TypedFeeDto"]; fee_amount_cents: string; fee_percentage: string };

export const feeCents = percentageOf;

export const feeShare = (cents: number, valueCents: number) =>
  divideHalfUp(BigInt(cents) * BigInt(wholePercentage), BigInt(valueCents));

export function calculatedFee({ value, fee_typed, fee_amount_cents, fee_percentage }: FeeValues) {
  const valueCents = parseMoney(value);
  if (!valueCents) return "";
  if (fee_typed === "percentage") {
    const share = parsePercentage(fee_percentage);
    return share === undefined ? "" : formatMoney(feeCents(share, valueCents));
  }
  const cents = parseMoney(fee_amount_cents);
  return cents === undefined ? "" : formatPercentage(feeShare(cents, valueCents));
}

export function checkFee(values: FeeValues, context: z.RefinementCtx) {
  const { value, fee_typed, fee_amount_cents, fee_percentage } = values;
  const refuse = (message: string) => context.addIssue({ code: "custom", path: [`fee_${fee_typed}`], message });
  if (fee_typed === "percentage") {
    if (!fee_percentage.trim()) return;
    const share = parsePercentage(fee_percentage);
    if (share === undefined) refuse("Use até 4 casas decimais, como 2,6.");
    else if (share > wholePercentage) refuse(aboveValue);
    return;
  }
  if (!fee_amount_cents.trim()) return;
  const cents = parseMoney(fee_amount_cents);
  const valueCents = parseMoney(value);
  if (cents === undefined) refuse(invalidMoney);
  else if (valueCents !== undefined && cents > valueCents) refuse(aboveValue);
}

export function toFeeBody({ fee_typed, fee_amount_cents, fee_percentage }: FeeValues): Schemas["FeeBody"] | null {
  if (fee_typed === "percentage") {
    const share = parsePercentage(fee_percentage);
    return share === undefined ? null : { percentage: formatPercentage(share).replace(",", ".") };
  }
  const amount_cents = parseMoney(fee_amount_cents);
  return amount_cents === undefined ? null : { amount_cents };
}

export function savedPercentage(percentage: string | null | undefined) {
  const share = parsePercentage(percentage?.replace(".", ",") ?? "");
  return share === undefined ? "" : formatPercentage(share);
}

export function toFeeValues(
  valueCents: number | null | undefined,
  fee: Schemas["FeeDto"] | null | undefined,
): FeeValues {
  return {
    value: typeof valueCents === "number" ? formatMoney(valueCents) : "",
    fee_typed: fee?.typed ?? "amount_cents",
    fee_amount_cents: typeof fee?.amount_cents === "number" ? formatMoney(fee.amount_cents) : "",
    fee_percentage: savedPercentage(fee?.percentage),
  };
}
