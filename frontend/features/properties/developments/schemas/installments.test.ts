import { expect, it } from "vitest";
import { installmentsText, simulate, simulationSchema, toSimulation, type SimulationValues } from "./installments";

it.each([
  [59_600_000, 6_000_000, 36, 250_000, { each: 250_000, last: 250_000, installments: 9_000_000, balance: 44_600_000 }],
  [10_000, 0, 3, undefined, { each: 3_333, last: 3_334, installments: 10_000, balance: 0 }],
  [10_000, 0, 1, undefined, { each: 10_000, last: 10_000, installments: 10_000, balance: 0 }],
  [59_600_000, 6_000_000, 600, undefined, { each: 89_333, last: 89_533, installments: 53_600_000, balance: 0 }],
  [10_000, 4_000, 2, 3_000, { each: 3_000, last: 3_000, installments: 6_000, balance: 0 }],
])("%i cents, %i down and %i installments of %s", (price, down, count, installment, expected) => {
  expect(simulate(price, down, count, installment)).toEqual({ down, count, ...expected });
});

it("always adds up to the price, to the cent", () => {
  for (const price of [1, 99, 10_000, 59_600_001, 99_999_999_999]) {
    for (const down of [0, 1, Math.floor(price / 3)]) {
      for (const count of [1, 2, 3, 7, 36, 599, 600]) {
        for (const installment of [undefined, 1, 33_333]) {
          const result = simulate(price, down, count, installment);
          if (!result) continue;
          const paid = Array.from({ length: count }, (_, index) => (index === count - 1 ? result.last : result.each));
          expect(paid.reduce((sum, cents) => sum + cents, 0)).toBe(result.installments);
          expect(down + result.installments + result.balance).toBe(price);
          expect(Math.min(...paid)).toBeGreaterThan(0);
          expect(result.balance).toBeGreaterThanOrEqual(0);
        }
      }
    }
  }
});

it.each([
  ["nothing left to divide", 10_000, 10_000, 1, undefined],
  ["less than one cent for each", 10_000, 9_998, 3, undefined],
  ["one cent above what is left", 10_000, 4_000, 1, 6_001],
])("does not fit: %s", (_, price, down, count, installment) => {
  expect(simulate(price, down, count, installment)).toBeUndefined();
});

const values: SimulationValues = { down: "60.000,00", count: "36", installment: "2.500,00" };
it.each<[Partial<SimulationValues>, string, string]>([
  [{ count: "" }, "count", "Informe de 1 a 600 parcelas."],
  [{ count: "0" }, "count", "Informe de 1 a 600 parcelas."],
  [{ count: "601" }, "count", "Informe de 1 a 600 parcelas."],
  [{ count: "1,5" }, "count", "Informe de 1 a 600 parcelas."],
  [{ down: "596.000,01" }, "down", "A entrada não pode passar do preço."],
  [{ down: "1.23" }, "down", "Informe um valor em reais, como 350.000,00."],
  [{ installment: "abc" }, "installment", "Informe um valor em reais, como 350.000,00."],
  [{ installment: "0" }, "installment", "Informe um valor maior que zero ou deixe vazio."],
  [{ count: "215" }, "count", "As parcelas não cabem no que falta pagar. Mude a entrada, a quantidade ou o valor."],
])("refuses %j", (more, field, message) => {
  const { error } = simulationSchema(59_600_000).safeParse({ ...values, ...more });
  expect(error?.issues.map((issue) => [issue.path.join("."), issue.message])).toEqual([[field, message]]);
});

it("starts from what the price list has, and takes an empty down payment as none", () => {
  const price = { price_cents: 59_600_000, down_payment_cents: 6_000_000, installment_cents: 250_000 };
  expect(toSimulation(price)).toEqual({ ...values, count: "" });
  expect(toSimulation({ price_cents: 1, down_payment_cents: null, installment_cents: null })).toEqual({ down: "", count: "", installment: "" });
  expect(simulationSchema(10_000).parse({ down: "", count: "3", installment: "" })).toMatchObject({ down: 0, installments: 10_000 });
});

it("says how many and of how much", () => {
  expect(installmentsText(simulate(10_000, 0, 3, undefined)!)).toBe("2 de R$ 33,33 e a última de R$ 33,34");
  expect(installmentsText(simulate(10_000, 0, 2, undefined)!)).toBe("2 de R$ 50,00");
  expect(installmentsText(simulate(10_000, 0, 1, undefined)!)).toBe("1 de R$ 100,00");
});
