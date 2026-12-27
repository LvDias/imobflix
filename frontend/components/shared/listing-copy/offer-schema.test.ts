import { expect, it } from "vitest";
import { crecisOf } from "./offer-schema";

it.each([
  ["11111", false, "11111"],
  ["11111", true, "11111-J"],
  ["11111-J", true, "11111-J"],
  ["11111j", true, "11111j"],
])("sends %s back so that it is found (company: %s)", (number, is_company, sent) => {
  expect(crecisOf([{ professional_name: "Ana Exemplo", creci: { number, state: "GO", is_company } }])).toEqual([{ number: sent, state: "GO" }]);
});
