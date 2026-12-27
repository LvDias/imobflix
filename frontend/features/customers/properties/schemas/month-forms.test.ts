import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { january, paid } from "../components/month-test-support";
import type { ControlStart, MonthDetail, RecordKind } from "./month";
import {
  amountsSchema,
  controlSchema,
  recordSchema,
  toAmounts,
  toControl,
  toRecord,
  type AmountValues,
  type ControlValues,
  type RecordValues,
} from "./month-forms";

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2027-02-22T15:00:00Z"), toFake: ["Date"] });
});
afterEach(() => {
  vi.useRealTimers();
});

const values = (changes: Partial<RecordValues> = {}): RecordValues => ({
  day: "2027-02-10",
  landlord: "",
  reason: "",
  feeKind: "administration",
  amount: "1.500,00",
  lateCharges: "",
  confirmsAdvance: false,
  ...changes,
});
const problems = (result: { error?: { issues: { path: PropertyKey[]; message: string }[] } }) =>
  Object.fromEntries((result.error?.issues ?? []).map(({ path, message }) => [String(path[0]), message]));

describe("a record of the month", () => {
  it.each<[string, RecordKind, MonthDetail, Partial<RecordValues>, Record<string, string>]>([
    ["a part of the rent", "receipt", january(), {}, {}],
    ["everything empty", "receipt", january(), { day: "", amount: "" }, { day: "Informe o dia.", amount: "Informe o valor." }],
    ["tomorrow", "receipt", january(), { day: "2027-02-23" }, { day: "Use hoje ou um dia que já passou." }],
    ["zero", "receipt", january(), { amount: "0" }, { amount: "Informe um valor maior que zero." }],
    ["zero with late charges", "receipt", january(), { amount: "0", lateCharges: "60" }, {}],
    [
      "more than what is missing",
      "receipt",
      january(),
      { amount: "2.500,01" },
      { amount: "Passa do que falta neste mês. Se houver multa e juros, informe ao lado." },
    ],
    ["a paid month, with late charges", "receipt", paid(), { amount: "", lateCharges: "60" }, {}],
    ["a paid month, with none", "receipt", paid(), { amount: "" }, { lateCharges: "Informe a multa e os juros." }],
    ["a transfer to nobody", "transfer", paid(), {}, { landlord: "Escolha para quem." }],
    // The API asks for the confirmation: it knows what there is to transfer at that moment.
    ["a transfer above what there is", "transfer", paid(), { landlord: "bia", amount: "9.000" }, {}],
    ["a deduction without a reason", "deduction", paid(), {}, { reason: "Escolha o motivo do desconto." }],
  ])("%s", (_, kind, month, changes, expected) => {
    expect(problems(recordSchema(kind, month).safeParse(values(changes)))).toEqual(expected);
  });

  it("sends only what is of its kind", () => {
    const typed = values({ landlord: "bia", reason: "repair", lateCharges: "60", amount: "1.000" });
    const sent = { on: "2027-02-10", amount: 100_000, lateCharges: 0, landlord: null, reason: null, confirmsAdvance: false };
    expect(toRecord("receipt", january(), typed)).toEqual({ ...sent, kind: "receipt", lateCharges: 6_000 });
    expect(toRecord("transfer", paid(), typed)).toEqual({ ...sent, kind: "transfer", landlord: "bia" });
    expect(toRecord("deduction", paid(), typed)).toEqual({ ...sent, kind: "deduction", reason: "repair" });
    expect(toRecord("fee", paid(), typed)).toEqual({ ...sent, kind: "fee", reason: "administration" });
    expect(toRecord("receipt", paid(), typed)).toMatchObject({ amount: 0, lateCharges: 6_000 });
  });
});

describe("the amounts of a month", () => {
  const typed: AmountValues = { rent: "2.400,00", condominium: "", propertyTax: "", fee: "250,00", confirmsLower: false };
  it.each([
    ["good", {}, {}],
    ["no rent", { rent: "0" }, { rent: "Para não cobrar nada, use Dispensar o mês." }],
    ["a fee above the rent", { fee: "2.400,01" }, { fee: "A taxa não pode passar do aluguel do mês." }],
    ["a fee of zero", { fee: "0" }, {}],
  ])("%s", (_, changes, expected) => {
    expect(problems(amountsSchema(january()).safeParse({ ...typed, ...changes }))).toEqual(expected);
  });

  it("leaves out what does not come with the rent", () => {
    expect(toAmounts(january(), typed)).toEqual({ rent: 240_000, condominium: null, propertyTax: null, fee: 25_000 });
  });
});

describe("turning the control on", () => {
  const start: ControlStart = {
    isOn: false,
    way: "account",
    startsIn: "2026-01",
    endsIn: "2028-02",
    firstMonth: "2027-02",
    charges: null,
    condominium: null,
    propertyTax: null,
    hasCondominium: true,
    hasPropertyTax: false,
    isChargeFixed: false,
    monthsToChangeFrom: [],
    payersFrom: null,
  };
  const typed: ControlValues = { month: "02", year: "2027", charges: "", condominium: "", propertyTax: "", payersFrom: "2027-03" };

  it("asks only for what the contract has", () => {
    expect(problems(controlSchema(start).safeParse(typed))).toEqual({
      charges: "Escolha de qual mês é o aluguel.",
      condominium: "Escolha quem paga o condomínio.",
    });
  });

  it("sends the choices", () => {
    expect(toControl(start, { ...typed, charges: "previous", condominium: "tenant" })).toEqual({
      firstMonth: "2027-02",
      charges: "previous",
      condominium: "tenant",
      propertyTax: null,
      payersFrom: null,
    });
  });
});
