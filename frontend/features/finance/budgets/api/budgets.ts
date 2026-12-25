import { useQuery } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answered } from "../../shared/api/answered";
import { financeKey } from "../../shared/api/use-books";
import { keepWithinBook } from "../../shared/components/finance-block";

type Schemas = components["schemas"];

export type BudgetUse = Schemas["BudgetUseDto"];
export type CategorySpending = Schemas["CategorySpendingDto"];
export type Reserve = Schemas["ReserveDto"];
export type ReserveTarget = Schemas["ReserveTargetDto"];
export type Month = { year: number; month: number };

export function useBudgets(bookId: string, year: number, month: number) {
  return useQuery({
    queryKey: [...financeKey(bookId), "budgets", year, month],
    ...keptForReturn,
    queryFn: async ({ signal }) => {
      const params = { path: { book_id: bookId }, query: { year, month } };
      const budgets = await answered(api.GET("/api/finance/books/{book_id}/budgets", { params, signal }));
      return { ...budgets, shown: { year, month } };
    },
    placeholderData: keepWithinBook(bookId),
  });
}

export const registerBudget = (book_id: string, body: Schemas["RegisterBudgetBody"]) =>
  answered(api.POST("/api/finance/books/{book_id}/budgets", { params: { path: { book_id } }, body }));

export const updateBudget = (book_id: string, id: string, body: Schemas["UpdateBudgetBody"]) =>
  answered(api.PUT("/api/finance/books/{book_id}/budgets/{id}", { params: { path: { book_id, id } }, body }));

export const removeBudget = (book_id: string, id: string, query: Month & { version: number }) =>
  answered(api.DELETE("/api/finance/books/{book_id}/budgets/{id}", { params: { path: { book_id, id }, query } }));

export function useReserve(bookId: string) {
  return useQuery({
    queryKey: [...financeKey(bookId), "reserve"],
    ...keptForReturn,
    queryFn: () => answered(api.GET("/api/finance/books/{book_id}/reserve", { params: { path: { book_id: bookId } } })),
  });
}

export const setReserveGoal = (book_id: string, body: Schemas["SetReserveGoalBody"]) =>
  answered(api.PUT("/api/finance/books/{book_id}/reserve", { params: { path: { book_id } }, body }));
