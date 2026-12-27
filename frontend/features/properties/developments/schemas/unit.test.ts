import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { unit101 } from "../test-support";
import { reservationSchema, toUnit, toUnitTerms, unitSchema } from "./unit";

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-27T15:00:00Z"), toFake: ["Date"] });
});
afterEach(() => {
  vi.useRealTimers();
});

const problems = (values: { date: string; time: string; accepts?: boolean }, asks = false) =>
  reservationSchema(asks)
    .safeParse({ accepts: false, ...values })
    .error?.issues.map(({ path, message }) => [path[0], message]) ?? [];

it.each([
  ["nothing", "", "", ["Informe o dia e a hora."]],
  ["only the day", "2027-01-05", "", ["Informe o dia e a hora."]],
  // 12:00 in São Paulo is this very instant.
  ["now", "2026-12-27", "12:00", ["Escolha um dia e uma hora que ainda não passaram."]],
  ["one minute from now", "2026-12-27", "12:01", []],
])("the end of a reservation: %s", (_, date, time, messages) => {
  expect(problems({ date, time }).map(([, message]) => message)).toEqual(messages);
});

it("asks for the confirmation only without the registration of the development", () => {
  const values = { date: "2027-01-05", time: "14:00" };
  expect(problems(values, true)).toEqual([["accepts", "Confirme que você já conferiu a reserva com a construtora."]]);
  expect(problems({ ...values, accepts: true }, true)).toEqual([]);
});

it("sends an empty field as null, and gives back what was saved", () => {
  const values = toUnit({ ...unit101, price_cents: 61_000_000 });
  expect(values.price).toBe("610.000,00");
  expect(toUnitTerms(values)).toEqual({
    floor_plan_id: unit101.floor_plan_id,
    block: "A",
    number: "101",
    floor: "10",
    price_cents: 61_000_000,
  });
  expect(toUnitTerms({ ...values, block: " ", floor: "", price: "" })).toMatchObject({ block: null, floor: null, price_cents: null });
  expect(unitSchema.safeParse({ ...values, price: "0" }).success).toBe(false);
  expect(unitSchema.safeParse({ ...values, number: " " }).success).toBe(false);
});
