import { useQuery } from "@tanstack/react-query";
import { answered } from "@/features/finance/shared/api/answered";
import { financeKey } from "@/features/finance/shared/api/use-books";
import { keepWithinBook } from "@/features/finance/shared/components/finance-block";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type Totals = Schemas["TotalsDto"];
export type Statement = Schemas["StatementDto"];
export type OpeningBalance = Schemas["OpeningBalanceDto"];
export type CashFlow = Schemas["CashFlowDto"];
export type CategoryTotal = Schemas["CategoryTotalDto"];
// With the month that it is of: while the next one loads, the numbers on screen are still the ones of before.
export type Summary = Schemas["SummaryDto"] & { shown: { year: number; month: number } };

export function useSummary(bookId: string, year: number, month: number) {
  return useQuery({
    queryKey: [...financeKey(bookId), "summary", year, month],
    queryFn: async ({ signal }) => {
      const params = { path: { book_id: bookId }, query: { year, month } };
      const summary = await answered(api.GET("/api/finance/books/{book_id}/summary", { params, signal }));
      return { ...summary, shown: { year, month } };
    },
    placeholderData: keepWithinBook(bookId),
  });
}

export function useCashFlow(bookId: string, year: number) {
  return useQuery({
    queryKey: [...financeKey(bookId), "cash-flow", year],
    queryFn: ({ signal }) =>
      answered(
        api.GET("/api/finance/books/{book_id}/cash-flow", { params: { path: { book_id: bookId }, query: { year } }, signal }),
      ),
    placeholderData: keepWithinBook(bookId),
  });
}
