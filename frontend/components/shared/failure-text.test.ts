import { expect, it } from "vitest";
import { ApiError } from "@/lib/api/client";
import { failureText } from "./failure-text";

const refused = (status: number, code: string) =>
  new ApiError(new Response(null, { status }), { error: { code, message: "Registro não encontrado.", field: null } });

it("says that a record is gone, and leaves the connection to other failures", () => {
  expect(failureText(refused(404, "not_found"))).toBe("Este registro não existe mais.");
  expect(failureText(refused(500, "internal"))).toMatch(/Verifique sua conexão/);
  expect(failureText(new TypeError("Failed to fetch"))).toMatch(/Verifique sua conexão/);
});
