import { beforeEach, describe, expect, it, vi } from "vitest";
import { buyerSchema, closingSchema, lossSchema, type ClosingValues } from "./closing";

const agreed: ClosingValues = {
  property_title: "Apartamento Exemplo",
  value: "350.000,00",
  fee_typed: "percentage",
  fee_amount_cents: "9.100,00",
  fee_percentage: "2,6",
  closed_on: "2026-12-22",
};
const problems = (result: ReturnType<typeof closingSchema.safeParse>) =>
  Object.fromEntries(result.error?.issues.map(({ path, message }) => [path.join("."), message]) ?? []);
const refused = (change: Partial<ClosingValues>) => problems(closingSchema.safeParse({ ...agreed, ...change }));

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
  return () => vi.useRealTimers();
});

describe("closingSchema", () => {
  it("accepts what was agreed, and a fee of zero", () => {
    expect(refused({})).toEqual({});
    expect(refused({ fee_typed: "amount_cents", fee_amount_cents: "0" })).toEqual({});
  });

  it("asks for everything that is empty at once", () => {
    expect(refused({ property_title: " ", value: "", fee_typed: "amount_cents", fee_amount_cents: "", closed_on: "" })).toEqual({
      property_title: "Informe o título do imóvel.",
      value: "Informe o valor de venda.",
      fee_amount_cents: "Informe os honorários ou zero.",
      closed_on: "Informe uma data válida.",
    });
  });

  it.each([
    [{ value: "0" }, { value: "Informe o valor de venda." }],
    [{ value: "12.34" }, { value: "Informe um valor em reais, como 350.000,00." }],
    [{ closed_on: "2026-12-23" }, { closed_on: "A data não pode ser futura." }],
    [{ fee_percentage: "2,61234" }, { fee_percentage: "Use até 4 casas decimais, como 2,6." }],
    [
      { fee_typed: "amount_cents" as const, fee_amount_cents: "350.000,01" },
      { fee_amount_cents: "Os honorários não podem passar do valor de venda." },
    ],
  ])("refuses %j", (change, expected) => {
    expect(refused(change)).toEqual(expected);
  });
});

it("asks for the text only of another reason", () => {
  expect(lossSchema.safeParse({ reason: "", text: "" }).error?.issues[0]?.message).toBe("Escolha um motivo.");
  expect(lossSchema.safeParse({ reason: "price", text: "" }).success).toBe(true);
  expect(lossSchema.safeParse({ reason: "other", text: " " }).error?.issues[0]?.path).toEqual(["text"]);
});

it("asks a buyer only for what is missing", () => {
  const empty = { document: "", rg: "", rg_issuer: "", zip_code: "", street: "", number: "", complement: "", district: "", city: "", state: "" };
  const result = buyerSchema("cpf", ["document", "city"]).safeParse(empty);
  expect(result.error?.issues.map(({ path }) => path[0]).toSorted()).toEqual(["city", "document"]);
});
