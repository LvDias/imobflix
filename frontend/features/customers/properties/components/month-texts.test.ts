import { describe, expect, it } from "vitest";
import { january, paid, receipt } from "./month-test-support";
import { contractTexts, dueText, missingTexts, monthChangeText, monthTitle, moveMonth, statusOf } from "./month-texts";

it("names a month and moves over the year", () => {
  expect(monthTitle("2027-01")).toBe("Janeiro de 2027");
  expect(moveMonth("2027-01", -1)).toBe("2026-12");
  expect(moveMonth("2026-12", 1)).toBe("2027-01");
});

it("says the day of the week only of a due date on a weekend", () => {
  expect(dueText(january())).toBe("R$ 2.500,00 · vence em 10/02/2027");
  expect(dueText(january({ dueOn: "2027-04-10" }))).toBe("R$ 2.500,00 · vence em 10/04/2027, sábado");
  expect(dueText(january({ situation: "late" }))).toBe("R$ 2.500,00 · venceu em 10/02/2027");
});

describe("what is missing in a month", () => {
  it.each([
    ["nothing was paid yet", january(), []],
    ["a part was paid", january({ missing: 100_000 }), ["Faltam R$ 1.000,00"]],
    ["one day late", january({ situation: "late", daysLate: 1 }), ["Há 1 dia. Faltam R$ 2.500,00"]],
    [
      "late, with a part to transfer",
      january({ situation: "late", daysLate: 12, missing: 100_000, toTransfer: 135_000, transferOn: "2027-02-15" }),
      ["Há 12 dias. Faltam R$ 1.000,00", "A repassar: R$ 1.350,00 em 15/02/2027"],
    ],
    ["without a day in the contract", paid({ transferOn: null }), ["A repassar: R$ 2.250,00"]],
    [
      "late in the second way, where only the fee comes to the broker",
      january({ way: "direct", situation: "late", daysLate: 12, missing: 100_000, late: 10_000, feeToReceive: 15_000 }),
      ["Em atraso há 12 dias", "Taxa a receber: R$ 150,00"],
    ],
    ["the second way", paid({ way: "direct", feeToReceive: 25_000 }), ["Taxa a receber: R$ 250,00"]],
    ["all done", paid({ toTransfer: 0 }), []],
    ["advanced", january({ advanced: 225_000 }), ["Você adiantou R$ 2.250,00"]],
    ["paid in excess", paid({ toTransfer: 0, paidInExcess: 142_857 }), ["Pago a mais: R$ 1.428,57"]],
    ["given up", january({ situation: "dismissed", missing: 0 }), []],
  ])("%s", (_, month, texts) => {
    expect(missingTexts(month)).toEqual(texts);
  });
});

describe("a month to check", () => {
  const less = "A locação acabou e, pelo contrato, este mês vale menos.";
  it.each([
    [
      "late, with what is missing by the contract, and not of the amount kept",
      january({ situation: "late", daysLate: 12, missing: 240_000, late: 97_143 }),
      ["Em atraso há 12 dias. Faltam R$ 971,43", less],
    ],
    ["with the contract covered, and nothing to ask for", january({ missing: 142_857 }), [less]],
    ["late in the second way", january({ way: "direct", situation: "late", daysLate: 1, late: 0 }), ["Em atraso há 1 dia", less]],
    ["paid whole", paid({ toTransfer: 0 }), ["Pago", less]],
  ])("says so before the situation: %s", (_, month, texts) => {
    const toCheck = { ...month, isToCheck: true };
    expect(statusOf(toCheck).label).toBe("A conferir");
    expect(missingTexts(toCheck)).toEqual(texts);
  });

  it("does not say that a day that is over is still to come", () => {
    expect(dueText(january({ isToCheck: true, dueOn: "2026-02-10" }))).toBe("R$ 2.500,00 · venceu em 10/02/2026");
    expect(dueText(january({ isToCheck: true, dueOn: "2099-02-10" }))).toBe("R$ 2.500,00 · vence em 10/02/2099");
  });
});

describe("a contract that changed after the record", () => {
  const { amounts } = january();
  it.each([
    ["the same", null, []],
    [
      "another total, whatever else changed",
      { ...amounts, rent: 262_050, fee: 26_205, total: 262_050 },
      ["Pelo contrato, este mês seria R$ 2.620,50. Aqui está R$ 2.500,00."],
    ],
    [
      "only the fee",
      { ...amounts, fee: 30_000, total: 250_000 },
      ["Pelo contrato, a taxa deste mês seria R$ 300,00. Aqui está R$ 250,00."],
    ],
    [
      "no month at all",
      { rent: 0, condominium: null, propertyTax: null, fee: 0, total: 0 },
      ["Pelo contrato, este mês não teria aluguel. O que foi pago passa a ser pago a mais."],
    ],
  ])("%s", (_, byContract, texts) => {
    expect(contractTexts(january({ byContract }))).toEqual(texts);
  });

  it("names the amounts that changed inside the same total", () => {
    const month = january({
      amounts: { ...amounts, rent: 200_000, condominium: 50_000 },
      byContract: { ...amounts, rent: 210_000, condominium: 40_000, total: 250_000 },
    });
    expect(contractTexts(month)).toEqual([
      "Pelo contrato, o aluguel deste mês seria R$ 2.100,00. Aqui está R$ 2.000,00.",
      "Pelo contrato, o condomínio deste mês seria R$ 400,00. Aqui está R$ 500,00.",
    ]);
  });
});

it.each([
  [receipt(), "account", "Recebido · R$ 1.500,00 · 10/02/2027"],
  [receipt({ lateCharges: 6_000 }), "account", "Recebido · R$ 1.500,00 e R$ 60,00 de multa e juros · 10/02/2027"],
  [receipt({ amount: 0, lateCharges: 6_000 }), "direct", "Pago ao proprietário · R$ 60,00 de multa e juros · 10/02/2027"],
  [receipt({ kind: "transfer", landlord: "Bia" }), "account", "Repassado para Bia · R$ 1.500,00 · 10/02/2027"],
  [receipt({ kind: "transfer", isRemoved: true }), "account", "Repassado · R$ 1.500,00 · 10/02/2027"],
  [receipt({ kind: "deduction", reason: "repair" }), "account", "Desconto: Conserto · R$ 1.500,00 · 10/02/2027"],
  [receipt({ kind: "fee", reason: "administration" }), "direct", "Taxa recebida: Administração · R$ 1.500,00 · 10/02/2027"],
  [
    {
      id: "valores",
      kind: "amounts",
      author: null,
      at: "2027-02-11T17:32:00Z",
      before: january().amounts,
      after: { ...january().amounts, rent: 240_000, fee: 24_000 },
    },
    "account",
    "Valores alterados: aluguel de R$ 2.500,00 para R$ 2.400,00, taxa de R$ 250,00 para R$ 240,00",
  ],
] as const)("says a line of the history: %#", (change, way, text) => {
  expect(monthChangeText(change, way)).toBe(text);
});
