import { expect, it } from "vitest";
import { parseAdjustment } from "@/components/shared/percentage";
import { adjustedPrice, adjustmentChanges, adjustmentProblem } from "./price-adjustment";
import { noPrice } from "./price-list";

const full = { price: "596.000,00", down: "60.000,00", installment: "2.500,00" };
const adjusted = (price: string, percentage: string) =>
  adjustedPrice({ ...noPrice, price }, parseAdjustment(percentage)!, false).price;

it.each([
  ["596.000,00", "3", "613.880,00"],
  ["596.000,00", "-3", "578.120,00"],
  ["596.000,00", "4,82", "624.727,20"],
  ["100,50", "0,5", "101,00"],
  ["1,00", "0,5", "1,01"],
  ["1,00", "-0,5", "1,00"],
  ["1,00", "0,4999", "1,00"],
  ["0,01", "100", "0,02"],
  ["333.333,33", "0,0001", "333.333,66"],
  ["999.999.999,99", "0,0001", "1.000.000.999,99"],
  ["999.999.999,99", "100", "1.999.999.999,98"],
])("R$ %s with %s%% is R$ %s, rounded once to the cent, half up", (price, percentage, expected) => {
  expect(adjusted(price, percentage)).toBe(expected);
});

it.each([
  ["", "Use até 4 casas decimais, como 4,82."],
  ["3.5", "Use até 4 casas decimais, como 4,82."],
  ["3,00001", "Use até 4 casas decimais, como 4,82."],
  ["0", "Com 0%, os preços não mudam."],
  ["-100", "A redução precisa ser menor que 100%."],
  ["100,0001", "O reajuste vai até 100%."],
  ["100", undefined],
  ["-99,9999", undefined],
  ["3%", undefined],
])("says what is wrong with %j", (typed, problem) => {
  expect(adjustmentProblem(typed)).toBe(problem);
});

it("changes only the price, unless the down payment and the installment are asked for", () => {
  expect(adjustedPrice(full, 30_000, false)).toEqual({ ...full, price: "613.880,00" });
  expect(adjustedPrice(full, 30_000, true)).toEqual({ price: "613.880,00", down: "61.800,00", installment: "2.575,00" });
  expect(adjustedPrice({ ...full, down: "", installment: "abc" }, 30_000, true)).toEqual({
    price: "613.880,00",
    down: "",
    installment: "abc",
  });
});

it("lists what changes, only of the chosen floor plans", () => {
  const prices = { a: full, b: { ...full, price: "0,01" }, c: full };
  expect(adjustmentChanges(prices, ["a", "b"], 30_000, false)).toEqual([
    { planId: "a", field: "price", from: "596.000,00", to: "613.880,00" },
  ]);
});
