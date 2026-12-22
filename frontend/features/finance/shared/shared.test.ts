import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { formatShare, formatShortMoney } from "./amounts";
import { movePeriod, periodLabel, readPeriod } from "./periods";
import { amountSchema, dateSchema, nameSchema, unsignedBalanceSchema } from "./schemas/fields";

const problem = (schema: typeof amountSchema | typeof dateSchema, text: string) =>
  schema.safeParse(text).error?.issues.map(({ message }) => message);

describe("balances and names", () => {
  it("accepts a zero balance and asks for the sign in its own field", () => {
    expect(unsignedBalanceSchema.parse("0")).toBe(0);
    expect(unsignedBalanceSchema.parse("1.234,5")).toBe(123_450);
    expect(problem(unsignedBalanceSchema, "-10")).toEqual(["Informe o valor sem o sinal e escolha Negativo."]);
    expect(problem(unsignedBalanceSchema, "1.000.000.000")).toEqual(["Este valor passa do limite."]);
  });

  it("counts the characters of a name as the API does", () => {
    expect(nameSchema.parse(` ${"🏠".repeat(60)} `)).toBe("🏠".repeat(60));
    expect(nameSchema.safeParse("a".repeat(61)).error?.issues[0].message).toBe("Use até 60 caracteres.");
    expect(nameSchema.safeParse("  ").error?.issues[0].message).toBe("Preencha este campo.");
  });
});

describe("amounts", () => {
  it("cuts percentages instead of rounding them", () => {
    expect(formatShare(7_996, 10_000)).toBe("79,9%");
    expect(formatShare(10_004, 10_000)).toBe("100,0%");
    expect(formatShare(29, 100)).toBe("29,0%");
  });

  it("shortens the money of an axis", () => {
    expect([0, 105_000, 1_000_000, -1_000_000, 150_000_000].map(formatShortMoney)).toEqual([
      "R$ 0",
      "R$ 1,05 mil",
      "R$ 10 mil",
      "−R$ 10 mil",
      "R$ 1,5 mi",
    ]);
  });

  it("accepts from one cent to the limit and explains the rest", () => {
    expect(amountSchema.parse("0,01")).toBe(1);
    expect(amountSchema.parse("999.999.999,99")).toBe(99_999_999_999);
    expect(problem(amountSchema, " ")).toEqual(["Preencha este campo."]);
    for (const text of ["0", "0,00", "-5", "−5", "R$ -5"]) {
      expect(problem(amountSchema, text)).toEqual(["Informe um valor maior que zero."]);
    }
    expect(problem(amountSchema, "1.000.000.000,00")).toEqual(["Este valor passa do limite."]);
    expect(problem(amountSchema, "1234.56")).toEqual(["Informe um valor em reais, como 350.000,00."]);
  });

  it("never takes a half-typed date as empty", () => {
    expect(dateSchema.parse("2026-12-22")).toBe("2026-12-22");
    expect(problem(dateSchema, "")).toEqual(["Preencha este campo."]);
    expect(problem(dateSchema, "incomplete")).toEqual(["Informe uma data válida."]);
  });
});

describe("periods", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2027-01-01T01:30:00Z"));
  });
  afterEach(() => vi.useRealTimers());

  it("starts in the current month of São Paulo", () => {
    expect(readPeriod("month", null, null).period).toEqual({ year: 2026, month: 12, wholeYear: false });
  });

  it("falls back only on the value that is wrong", () => {
    expect(readPeriod("month", "2024", "13")).toEqual({
      period: { year: 2024, month: 12, wholeYear: false },
      yearValid: true,
      monthValid: false,
    });
    expect(readPeriod("month", "26", "3")).toEqual({
      period: { year: 2026, month: 3, wholeYear: false },
      yearValid: false,
      monthValid: true,
    });
  });

  it("takes the whole year only where the page has it", () => {
    expect(readPeriod("month-or-year", "2025", "todos").period.wholeYear).toBe(true);
    expect(readPeriod("month", "2025", "todos").monthValid).toBe(false);
    expect(readPeriod("year", "2025", "todos")).toMatchObject({ period: { year: 2025, wholeYear: true }, monthValid: true });
  });

  it("moves across the year", () => {
    expect(movePeriod({ year: 2026, month: 12, wholeYear: false }, 1)).toEqual({ year: 2027, month: 1, wholeYear: false });
    expect(movePeriod({ year: 2026, month: 1, wholeYear: false }, -1)).toEqual({ year: 2025, month: 12, wholeYear: false });
    expect(movePeriod({ year: 2026, month: 3, wholeYear: true }, -1).year).toBe(2025);
  });

  it("names the period", () => {
    expect(periodLabel({ year: 2026, month: 3, wholeYear: false })).toBe("março de 2026");
    expect(periodLabel({ year: 2026, month: 3, wholeYear: true })).toBe("2026");
  });
});
