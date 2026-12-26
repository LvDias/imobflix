import { expect, it } from "vitest";
import { ApiError } from "@/lib/api/client";
import { dropDoubt, saidDoubt } from "./lasting-notice";

const failure = (status: number, code: string) =>
  new ApiError(new Response(null, { status }), { error: { code, message: "Mudou." } });
const said = (error: unknown, key = "a") => saidDoubt(error, key, "foi salvo", "confira antes de repetir");

it("keeps the doubt of a write without an answer when the next try is refused because the data changed", () => {
  const stale = failure(409, "conflict");
  expect(said(stale)).toBe(false);
  expect(said(new TypeError("Failed to fetch"))).toBe(true);
  expect(said(stale, "b")).toBe(false);
  expect(said(stale)).toBe(true);
  expect(said(stale)).toBe(true);
  dropDoubt("a");
  expect(said(stale)).toBe(false);
});

it.each([
  [404, "not_found"],
  [409, "refused"],
])("ends the doubt with an answer about the record itself (%s, %s)", (status, code) => {
  said(new TypeError("Failed to fetch"));
  expect(said(failure(status, code))).toBe(false);
  expect(said(failure(409, "conflict"))).toBe(false);
});
