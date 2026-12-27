import { expect, it } from "vitest";
import { parseAdjustment } from "@/components/shared/percentage";
import { adjustedRent, oneYearAfter } from "./rent-adjustment";

it.each([
  ["4,82", 250_000, 262_050],
  ["-1", 250_000, 247_500],
  ["−1%", 250_000, 247_500],
  ["100", 250_000, 500_000],
  ["100,0001", 250_000, undefined],
  ["0", 250_000, undefined],
  ["0,5", 100, 101],
  ["-0,5", 100, 100],
  ["-100", 250_000, undefined],
])("adjusts by %s%% a rent of %i cents to %s", (typed, rent, adjusted) => {
  expect(adjustedRent(rent, parseAdjustment(typed))).toBe(adjusted);
});

it.each(["", "-", "abc", "4,82001", "--1"])("does not take %j as a percentage", (typed) => {
  expect(parseAdjustment(typed)).toBeUndefined();
});

it.each([
  ["2027-01-31", "2028-01-31"],
  ["2028-02-29", "2029-02-28"],
])("one year after %s is %s", (day, next) => {
  expect(oneYearAfter(day)).toBe(next);
});
