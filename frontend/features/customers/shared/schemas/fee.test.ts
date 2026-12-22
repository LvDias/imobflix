import { expect, it } from "vitest";
import { calculatedFee, feeCents, feeShare, formatPercentage, parsePercentage, toFeeBody } from "./fee";

it.each([
  ["2,6", 35_000_000, 910_000],
  ["2,5", 123_460, 3_087],
  ["0", 35_000_000, 0],
  ["33,3333", 1, 0],
  ["50", 1, 1],
])("%s%% of %i cents is %i", (typed, value, cents) => {
  expect(feeCents(parsePercentage(typed)!, value)).toBe(cents);
});

it.each([
  [1_000_000, 33_333_333, "3"],
  [910_000, 35_000_000, "2,6"],
  [1, 2_000_000, "0,0001"],
  [1, 2_000_001, "0"],
])("%i cents of %i is %s%%", (cents, value, expected) => {
  expect(formatPercentage(feeShare(cents, value))).toBe(expected);
});

it("refuses a dot, a sign and a fifth decimal", () => {
  for (const text of ["2.6", "-1", "2,60001", "", ","]) expect(parsePercentage(text)).toBeUndefined();
});

it("sends only the one that was typed", () => {
  const values = { value: "350.000,00", fee_amount_cents: "9.100,00", fee_percentage: "2,60" };
  expect(toFeeBody({ ...values, fee_typed: "percentage" })).toEqual({ percentage: "2.6" });
  expect(toFeeBody({ ...values, fee_typed: "amount_cents" })).toEqual({ amount_cents: 910_000 });
  expect(toFeeBody({ ...values, fee_amount_cents: "", fee_typed: "amount_cents" })).toBeNull();
  expect(calculatedFee({ ...values, value: "0", fee_typed: "percentage" })).toBe("");
});
