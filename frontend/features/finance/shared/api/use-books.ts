import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { keptForReturn } from "@/lib/kept-for-return";
import { answered } from "./answered";

export type Book = components["schemas"]["BookDto"];

export const financeKey = (scope: string) => ["finance", scope];
export const booksKey = financeKey("books");

export function useBooks() {
  return useQuery({ ...keptForReturn, queryKey: booksKey, queryFn: () => answered(api.GET("/api/finance/books")) });
}
