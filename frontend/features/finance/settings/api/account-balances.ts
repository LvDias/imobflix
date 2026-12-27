import { useQuery } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answered, answeredBody } from "../../shared/api/answered";
import { financeKey } from "../../shared/api/use-books";
import { keepWithinBook } from "../../shared/components/finance-block";

type Schemas = components["schemas"];

export type TypedBalance = Schemas["AccountBalanceDto"];
export type AccountWithBalance = Schemas["AccountWithBalanceDto"];
export type BalanceCheck = Schemas["AccountBalanceCheckDto"];
export type AccountMove = Schemas["AccountMoveDto"];

export const movesPerPage = 20;

export function useAccountBalances(bookId: string) {
  return useQuery({
    queryKey: [...financeKey(bookId), "account-balances"],
    ...keptForReturn,
    queryFn: () =>
      answered(api.GET("/api/finance/books/{book_id}/account-balances", { params: { path: { book_id: bookId } } })),
  });
}

export const saveBalance = (
  book_id: string,
  id: string,
  { date, amount }: { date: string; amount: number },
  version: number | null,
) =>
  answered(
    api.PUT("/api/finance/books/{book_id}/accounts/{id}/balances/{date}", {
      params: { path: { book_id, id, date } },
      body: { amount, version },
    }),
  );

export const removeBalance = (book_id: string, id: string, { date, version }: TypedBalance) =>
  answered(
    api.DELETE("/api/finance/books/{book_id}/accounts/{id}/balances/{date}", {
      params: { path: { book_id, id, date }, query: { version } },
    }),
  );

export const checkBalance = (book_id: string, id: string, query: { date: string; amount: number }) =>
  answered(
    api.GET("/api/finance/books/{book_id}/accounts/{id}/balance-check", { params: { path: { book_id, id }, query } }),
  );

export function useAccountMoves(bookId: string, page: number) {
  return useQuery({
    queryKey: [...financeKey(bookId), "account-moves", page],
    ...keptForReturn,
    queryFn: () =>
      answeredBody(
        api.GET("/api/finance/books/{book_id}/account-moves", {
          params: { path: { book_id: bookId }, query: { page, per_page: movesPerPage } },
        }),
      ),
    placeholderData: keepWithinBook(bookId),
  });
}

export const registerMove = (book_id: string, body: Schemas["RegisterAccountMoveBody"]) =>
  answered(api.POST("/api/finance/books/{book_id}/account-moves", { params: { path: { book_id } }, body }));

export const removeMove = (book_id: string, id: string) =>
  answered(api.DELETE("/api/finance/books/{book_id}/account-moves/{id}", { params: { path: { book_id, id } } }));
