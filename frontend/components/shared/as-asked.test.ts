import { expect, it } from "vitest";
import { isAsSent } from "./as-asked";

it.each<[string, object, object, boolean]>([
  ["the same", { name: "Bia", city: null }, { name: "Bia", version: 4 }, true],
  ["another value", { name: "Bia" }, { name: "Bia Lima" }, false],
  ["cleared, and still there", { city: null }, { city: "Goiânia" }, false],
  ["what was not sent", { document: undefined, name: "Bia" }, { document: { masked: "***" }, name: "Bia" }, true],
  ["a document, which comes masked", { document: { type: "cpf", value: "1" } }, { document: { type: "cpf", masked: "***" } }, false],
  ["a list in another order", { profiles: ["buyer", "seller"] }, { profiles: ["seller", "buyer"] }, true],
  ["a list with one more", { profiles: ["buyer"] }, { profiles: ["seller", "buyer"] }, false],
])("compares what was sent with what the record has: %s", (_, sent, now, same) => {
  expect(isAsSent(sent, now)).toBe(same);
});
