import { expect, it } from "vitest";
import { ApiError } from "@/lib/api/client";
import { failureText, retryAdvice } from "./failure-text";

const refused = (status: number, code: string) =>
  new ApiError(new Response(null, { status }), { error: { code, message: "Registro não encontrado.", field: null } });

it("blames the connection only when no answer came", () => {
  expect(failureText(refused(404, "not_found"))).toBe("Este registro não existe mais.");
  expect(failureText(refused(500, "internal"))).toMatch(/O problema é nosso/);
  expect(retryAdvice(refused(503, "internal"))).toMatch(/não da sua conexão/);
  expect(retryAdvice(new TypeError("Failed to fetch"))).toMatch(/conexão/);
  expect(failureText(new TypeError("Failed to fetch"))).toMatch(/Verifique sua conexão/);
});
