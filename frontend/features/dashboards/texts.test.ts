import { expect, it } from "vitest";
import { highest, isAlone } from "./texts";

const rows = [["Janeiro de 2026", null], ["Fevereiro de 2026", -500], ["Março de 2026", -900]].map(([label, value]) => ({
  key: String(label), label: String(label), values: [value as number | null, null],
}));

it("leaves out of the sentence of a chart the months without a value, which are not zero", () => {
  const columns = ["Resultado", "Receitas"].map((label) => ({ label, total: null, previous_total: null }));
  expect(highest({ rows, columns, unit: "cents" })).toBe(
    "Resultado: o maior mês foi fevereiro de 2026, com menos R$ 5,00. Receitas: ainda sem valor.",
  );
});

it("finds the month that a line would not draw, because it has no value on either side", () => {
  const of = (...values: (number | null)[]) => values.map((value, index) => ({ key: String(index), label: String(index), values: [value] }));
  const alone = (...values: (number | null)[]) => values.flatMap((_, index) => (isAlone(of(...values), index, 0) ? [index] : []));
  expect(alone(700, null, null)).toEqual([0]);
  expect(alone(700)).toEqual([0]);
  expect(alone(null, 0, null, 5, 6)).toEqual([1]);
  expect(alone(1, 2, null)).toEqual([]);
});
