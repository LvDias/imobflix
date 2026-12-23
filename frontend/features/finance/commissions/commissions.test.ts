import { describe, expect, it } from "vitest";
import { equalParts, sumOfParts, sumText } from "./parts";
import { confirmationSchema, differenceOf, type ConfirmationInput } from "./schemas/confirmation";
import { shownPercentage } from "./texts";

const input = (more: Partial<ConfirmationInput> = {}): ConfirmationInput => ({
  book: "empresa",
  amount: "8.000,00",
  category: "vendas",
  installments: "1",
  date: "2026-12-22",
  parts: [],
  ...more,
});
const problemsOf = (more: Partial<ConfirmationInput>) =>
  confirmationSchema.safeParse(input(more)).error?.issues.map(({ path, message }) => [path.join("."), message]);

describe("the parts", () => {
  it("lose no cent and keep the original day", () => {
    const parts = equalParts(100_000, 3, "2026-10-31");
    expect(parts).toEqual([
      { date: "2026-10-31", amount: "333,34" },
      { date: "2026-11-30", amount: "333,33" },
      { date: "2026-12-31", amount: "333,33" },
    ]);
    expect(sumOfParts(parts)).toBe(100_000);
    expect(sumOfParts(equalParts(99_999_999_999, 120, "2026-01-31"))).toBe(99_999_999_999);
  });

  it("say how much is missing or exceeds, and nothing with an amount that cannot be read", () => {
    expect(sumText(800_000, 800_000)).toBe("Soma das parcelas: R$\u00a08.000,00.");
    expect(sumText(790_000, 800_000)).toBe("Soma das parcelas: R$\u00a07.900,00. Faltam R$\u00a0100,00.");
    expect(sumText(810_000, 800_000)).toBe("Soma das parcelas: R$\u00a08.100,00. Passou R$\u00a0100,00.");
    expect(sumOfParts([{ date: "", amount: "1" }, { date: "", amount: "" }])).toBeUndefined();
  });
});

describe("what is sent", () => {
  it("is one date for a single payment, and each part otherwise", () => {
    expect(confirmationSchema.parse(input())).toEqual({
      book: "empresa",
      amount: 800_000,
      category: "vendas",
      date: "2026-12-22",
      installments: 1,
    });
    const body = confirmationSchema.parse(input({ installments: "2", parts: equalParts(790_000, 2, "2026-12-22") }));
    expect(body).toEqual({
      book: "empresa",
      amount: 800_000,
      category: "vendas",
      parts: [
        { date: "2026-12-22", amount: 395_000 },
        { date: "2027-01-22", amount: 395_000 },
      ],
    });
    expect(differenceOf(body)).toEqual({ sum: 790_000, amount: 800_000 });
  });

  it("never has another number of parts than the installments", () => {
    const parts = equalParts(800_000, 3, "2026-12-22");
    expect(problemsOf({ installments: "5", parts })).toEqual([
      ["installments", "As parcelas não estão divididas em 5. Digite o número de novo."],
    ]);
    expect(confirmationSchema.parse(input({ parts }))).toMatchObject({ date: "2026-12-22", installments: 1 });
  });

  it("refuses what the API refuses, on the field", () => {
    expect(problemsOf({ category: "", installments: "121" })).toEqual([
      ["category", "Escolha uma categoria."],
      ["installments", "Informe de 1 a 120."],
    ]);
    expect(problemsOf({ installments: "0" })?.[0][0]).toBe("installments");
    expect(problemsOf({ amount: "0,02", installments: "3" })).toEqual([
      ["installments", "O valor é baixo demais para 3 parcelas."],
    ]);
    expect(problemsOf({ installments: "2", parts: [{ date: "2200-01-01", amount: "1" }, { date: "", amount: "0" }] })).toEqual([
      ["parts.0.date", "Informe uma data válida."],
      ["parts.1.date", "Preencha este campo."],
      ["parts.1.amount", "Informe um valor maior que zero."],
    ]);
  });
});

it("shows the percentage of the deal without extra zeros", () => {
  expect(["2.6000", "0.0500", "2.5714", "100.0000"].map(shownPercentage)).toEqual(["2,6%", "0,05%", "2,5714%", "100%"]);
});
