import { expect, it } from "vitest";
import { highest } from "./texts";

const rows = [["Janeiro de 2026", null], ["Fevereiro de 2026", -500], ["Março de 2026", -900]].map(([label, value]) => ({
  key: String(label), label: String(label), values: [value as number | null, null],
}));

it("leaves out of the sentence of a chart the months without a value, which are not zero", () => {
  const columns = ["Resultado", "Receitas"].map((label) => ({ label, total: null, previous_total: null }));
  expect(highest({ rows, columns, unit: "cents" })).toBe(
    "Resultado: o maior mês foi fevereiro de 2026, com menos R$ 5,00. Receitas: ainda sem valor.",
  );
});
