import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { expect, it } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { server } from "@/test/server";
import { useCharges } from "./charges/api/charges";
import { useCommissions, useSimilarIncome } from "./commissions/api/commissions";
import { useTransfer } from "./entries/api/transfers";
import { importQuery } from "./import/api/imports";
import { useFinanceMembers } from "./settings/api/books";
import { useBooks } from "./shared/api/use-books";

const hour = 60 * 60_000;

function timeOf(useReading: () => unknown) {
  server.use(http.get("*/api/finance/*", () => HttpResponse.json({ data: [] })));
  const client = createQueryClient();
  renderHook(useReading, {
    wrapper: ({ children }) => <QueryClientProvider client={client}>{children}</QueryClientProvider>,
  });
  const [query] = client.getQueryCache().getAll();
  return query.gcTime;
}

it("keeps for 1 hour what a sheet hangs from", () => {
  expect(timeOf(useBooks)).toBe(hour);
  expect(timeOf(useFinanceMembers)).toBe(hour);
  expect(timeOf(() => useCharges("empresa"))).toBe(hour);
  expect(timeOf(() => useSimilarIncome("empresa", "comissao"))).toBe(hour);
});

it("does not keep a transfer, the commissions nor a statement for that long", () => {
  expect(timeOf(() => useTransfer("transferencia"))).toBe(0);
  expect(timeOf(() => useCommissions("to_review", 1))).toBeLessThan(hour);
  expect(importQuery("empresa", "extrato").gcTime ?? 0).toBeLessThan(hour);
});
