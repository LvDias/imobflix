import { describe, expect, it } from "vitest";
import type { Payoff, Simulation } from "./api/debts";
import { cardDebtSchema, dueDaysFrom, extraSchema, loanSchema } from "./schemas/debts";
import { currentPlanText, monthsText, shownRate, simulationText } from "./texts";

const payoff = (months: number, interest: number): Payoff => ({ months, interest, year: 2028, month: 2 });
const simulation = (
  total: Payoff | null,
  without: Payoff | null,
  saving: Simulation["saving"] = null,
): Simulation => ({ with_extra: { debts: [], total }, without_extra: { debts: [], total: without }, saving });

const debt = { name: "Cartão", card: "", balance: "4.000,00", monthly_rate: "12,5", monthly_payment: "600" };
const loan = {
  name: "Carro",
  installment: "1.200",
  total_installments: "48",
  paid_installments: "12",
  next_due_on: "2027-01-10",
  due_day: "",
  monthly_rate: "",
};
const problems = (result: { error?: { issues: { message: string }[] } }) =>
  result.error?.issues.map(({ message }) => message);

describe("the day of every month", () => {
  it.each([
    ["2027-02-28", ["28", "29", "30", "31"]],
    ["2028-02-29", ["29", "30", "31"]],
    ["2027-04-30", ["30", "31"]],
    ["2028-02-28", []],
    ["2027-04-29", []],
    ["2027-01-31", []],
    ["0002-02-28", []],
    ["incomplete", []],
    ["", []],
  ])("may be, for %s, one of %o", (date, days) => {
    expect(dueDaysFrom(date)).toEqual(days);
  });

  it("is required and sent only when the date leaves a doubt", () => {
    const february = { ...loan, next_due_on: "2027-02-28" };
    expect(problems(loanSchema.safeParse(february))).toEqual(["Escolha o dia do vencimento."]);
    expect(problems(loanSchema.safeParse({ ...february, due_day: "10" }))).toEqual(["Escolha o dia do vencimento."]);
    expect(loanSchema.parse({ ...february, due_day: "31" }).due_day).toBe(31);
    expect(loanSchema.parse({ ...loan, due_day: "31" })).not.toHaveProperty("due_day");
  });
});

describe("the rate", () => {
  it("takes a comma or a dot and up to 4 places, from 0 to 100", () => {
    for (const [typed, sent] of [["12,5", "12.5"], ["1.2", "1.2"], [" 0 ", "0"], ["100", "100"], ["0,0001", "0.0001"]]) {
      expect(cardDebtSchema.parse({ ...debt, monthly_rate: typed }).monthly_rate).toBe(sent);
    }
    for (const typed of ["100,1", "-1", "1,", "0,00001", "1e1", "abc"]) {
      expect(problems(cardDebtSchema.safeParse({ ...debt, monthly_rate: typed }))).toEqual([
        "Informe uma taxa de 0 a 100%, com até 4 casas decimais.",
      ]);
    }
  });

  it("is required in a card debt and optional in a loan", () => {
    expect(problems(cardDebtSchema.safeParse({ ...debt, monthly_rate: " " }))).toEqual(["Preencha este campo."]);
    expect(loanSchema.parse(loan).monthly_rate).toBeNull();
    expect(loanSchema.parse({ ...loan, monthly_rate: "0" }).monthly_rate).toBe("0");
  });

  it("is shown with a comma", () => {
    expect(shownRate("12.5")).toBe("12,5%");
  });
});

describe("the installments", () => {
  it("go from 1 to 600 and the paid ones stay within the total", () => {
    expect(loanSchema.parse({ ...loan, total_installments: "600", paid_installments: "600" }).paid_installments).toBe(600);
    for (const total_installments of ["0", "601", "1,5"]) {
      expect(problems(loanSchema.safeParse({ ...loan, total_installments }))).toEqual(["Informe de 1 a 600 parcelas."]);
    }
    expect(problems(loanSchema.safeParse({ ...loan, paid_installments: "49" }))).toEqual([
      "Não pode passar do total de parcelas.",
    ]);
  });
});

describe("the extra payment", () => {
  it("is optional, and zero is the same as none", () => {
    for (const extra of ["", " ", "0", "0,00"]) expect(extraSchema.parse({ extra }).extra).toBeNull();
    expect(extraSchema.parse({ extra: "300" }).extra).toBe(30_000);
    expect(problems(extraSchema.safeParse({ extra: "-5" }))).toEqual(["Informe um valor maior que zero."]);
    expect(problems(extraSchema.safeParse({ extra: "1.000.000.000" }))).toEqual(["Este valor passa do limite."]);
  });

  it("is told by what it changes", () => {
    const text = (...parts: Parameters<typeof simulation>) => simulationText(30_000, simulation(...parts));
    expect(text(payoff(14, 207_000), payoff(26, 390_000), { months: 12, interest: 183_000 })).toBe(
      "Pagando R$ 300,00 a mais por mês, você quita em 14 meses em vez de 26 e economiza R$ 1.830,00 em juros.",
    );
    expect(text(payoff(1, 100), payoff(1, 200), { months: 0, interest: 100 })).toBe(
      "Pagando R$ 300,00 a mais por mês, você quita no mesmo prazo (1 mês) e economiza R$ 1,00 em juros.",
    );
    expect(text(payoff(3, 0), payoff(5, 0), { months: 2, interest: 0 })).toBe(
      "Pagando R$ 300,00 a mais por mês, você quita em 3 meses em vez de 5. Os juros não mudam.",
    );
    expect(text(payoff(20, 1_000), null)).toBe(
      "Pagando R$ 300,00 a mais por mês, você quita em 20 meses e paga R$ 10,00 de juros. Sem o extra, uma das dívidas não quita.",
    );
    expect(text(null, null)).toBe("Mesmo pagando R$ 300,00 a mais por mês, uma das dívidas não quita.");
  });
});

it("tells the current plan", () => {
  expect(monthsText(1)).toBe("1 mês");
  expect(currentPlanText({ debts: [], total: payoff(26, 390_000) })).toBe(
    "No ritmo atual, você quita tudo em 26 meses e paga R$ 3.900,00 de juros.",
  );
  expect(currentPlanText({ debts: [], total: null })).toBe("Uma das dívidas não quita com o pagamento atual.");
});
