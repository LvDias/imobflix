import { useQuery } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answered } from "../../shared/api/answered";
import { financeKey } from "../../shared/api/use-books";

export type OpeningBalance = components["schemas"]["OpeningBalanceDto"];

export function useOpeningBalances(bookId: string) {
  return useQuery({
    queryKey: [...financeKey(bookId), "opening-balances"],
    ...keptForReturn,
    queryFn: () =>
      answered(
        api.GET("/api/finance/books/{book_id}/opening-balances", { params: { path: { book_id: bookId } } }),
      ),
  });
}

export const saveOpeningBalance = (book_id: string, year: number, amount: number, version: number | null) =>
  answered(
    api.PUT("/api/finance/books/{book_id}/opening-balances/{year}", {
      params: { path: { book_id, year } },
      body: { amount, version },
    }),
  );

export const removeOpeningBalance = (book_id: string, year: number, version: number) =>
  answered(
    api.DELETE("/api/finance/books/{book_id}/opening-balances/{year}", {
      params: { path: { book_id, year }, query: { version } },
    }),
  );
