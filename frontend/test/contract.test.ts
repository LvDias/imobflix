import { expect, it } from "vitest";
import { outsideContract } from "./contract";

const asked = (method: string, path: string) => ({ method, url: `http://localhost:3000/api/${path}` });

it.each([
  ["DELETE", "dashboards/painel", 200, "DELETE /api/dashboards/painel answered 200, and the contract has 204"],
  ["DELETE", "dashboards/painel", 204, undefined],
  ["DELETE", "dashboards/painel", 404, undefined],
  ["POST", "dashboards", 200, "POST /api/dashboards answered 200, and the contract has 201"],
  ["GET", "contacts/removed?page=1", 200, undefined],
  ["POST", "contacts/removed/invented", 500, "POST /api/contacts/removed/invented is not in the contract"],
])("compares a simulated answer with the contract: %s %s %i", (method, path, status, expected) => {
  expect(outsideContract(asked(method, path), status)).toBe(expected);
});
