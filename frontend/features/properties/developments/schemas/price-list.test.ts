import { describe, expect, it } from "vitest";
import {
  countText,
  formFieldOf,
  keepTyped,
  noPrice,
  priceListSchema,
  toPriceListTerms,
  type PriceListValues,
} from "./price-list";

const ids = ["a", "b"];
const full = { price: "596.000,00", down: "60.000,00", installment: "2.500,00" };
const values = (more: Partial<PriceListValues> = {}): PriceListValues => ({
  starts_on: "2027-01-01",
  ends_on: "",
  prices: { a: full, b: noPrice },
  ...more,
});
const problems = (more: Partial<PriceListValues>) =>
  priceListSchema(ids)
    .safeParse(values(more))
    .error?.issues.map(({ path, message }) => [path.join("."), message]);

describe("a price list", () => {
  it("is saved whole, with null where there is no price", () => {
    expect(problems({})).toBeUndefined();
    expect(toPriceListTerms(values(), ids)).toEqual({
      starts_on: "2027-01-01",
      ends_on: null,
      prices: [
        { floor_plan_id: "a", price_cents: 59_600_000, down_payment_cents: 6_000_000, installment_cents: 250_000 },
        { floor_plan_id: "b", price_cents: null, down_payment_cents: null, installment_cents: null },
      ],
    });
  });

  it.each<[Partial<PriceListValues>, string, string]>([
    [{ starts_on: "" }, "starts_on", "Informe a partir de quando a tabela vale."],
    [{ ends_on: "2026-12-31" }, "ends_on", "O último dia não pode ser antes do primeiro."],
    [{ prices: { a: noPrice, b: noPrice } }, "prices.a.price", "Informe o preço de pelo menos uma planta."],
    [
      { prices: { a: { ...full, down: "596.000,01" }, b: noPrice } },
      "prices.a.down",
      "A entrada não pode passar do preço.",
    ],
    [{ prices: { a: full, b: { ...noPrice, installment: "1" } } }, "prices.b.price", "Informe também o preço."],
    [{ prices: { a: { ...full, price: "1.23" }, b: noPrice } }, "prices.a.price", "Informe um valor em reais, como 350.000,00."],
  ])("refuses %j", (more, field, message) => {
    expect(problems(more)).toEqual([[field, message]]);
  });

  it("takes the highest amounts of the API, and refuses one cent more before saving", () => {
    const most = "999.999.999,99";
    const above = "1.000.000.000,00";
    const withPrices = (a: typeof full) => problems({ prices: { a, b: noPrice } });
    expect(withPrices({ price: most, down: most, installment: most })).toBeUndefined();
    expect(withPrices({ price: above, down: above, installment: above })).toEqual([
      ["prices.a.price", "Informe um valor maior que zero, até R$ 999.999.999,99."],
      ["prices.a.down", "Informe um valor de zero até R$ 999.999.999,99."],
      ["prices.a.installment", "Informe um valor de zero até R$ 999.999.999,99."],
    ]);
  });

  it("needs no price when the ones it has are of removed floor plans", () => {
    const empty = values({ prices: { a: noPrice, b: noPrice } });
    expect(priceListSchema(ids, false).safeParse(empty).success).toBe(true);
  });

  it("ends on the first day at the earliest", () => {
    expect(problems({ ends_on: "2027-01-01" })).toBeUndefined();
  });
});

it("keeps what was typed over what somebody else saved, and takes the rest", () => {
  const before = values({ prices: { a: full, b: noPrice } });
  const typed = values({ prices: { a: { ...full, price: "600.000,00" }, b: noPrice } });
  const now = values({
    ends_on: "2027-01-31",
    prices: { a: { ...full, price: "597.000,00", down: "61.000,00" }, c: noPrice },
  });
  expect(keepTyped(now, before, typed)).toEqual({
    starts_on: "2027-01-01",
    ends_on: "2027-01-31",
    prices: { a: { ...full, price: "600.000,00", down: "61.000,00" }, c: noPrice },
  });
});

it("finds the field that the API names", () => {
  expect(formFieldOf("prices[1].down_payment_cents", ids)).toBe("prices.b.down");
  expect(formFieldOf("prices", ids)).toBe("prices.a.price");
  expect(formFieldOf("starts_on", ids)).toBe("starts_on");
  expect(formFieldOf("prices[9].price_cents", ids)).toBeUndefined();
  expect(formFieldOf(null, ids)).toBeUndefined();
});

it("counts what changed and what has no price", () => {
  const before = values();
  const count = (prices: PriceListValues["prices"], compares = true) =>
    countText(values({ prices }), before, ids, compares);
  expect(count({ a: { ...full, price: "596000" }, b: noPrice })).toBe("Nenhum preço mudou. 1 planta sem preço.");
  expect(count({ a: noPrice, b: noPrice })).toBe("Mudou 1 preço. 2 plantas sem preço.");
  expect(count({ a: { ...full, installment: "2.600,00" }, b: full })).toBe("Mudaram 2 preços.");
  expect(count({ a: full, b: noPrice }, false)).toBe("1 planta sem preço.");
});
