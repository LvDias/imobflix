import { useQuery } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answered } from "./answered";

export type Book = components["schemas"]["BookDto"];

export const financeKey = (scope: string) => ["finance", scope];
export const booksKey = financeKey("books");

export function useBooks() {
  return useQuery({ queryKey: booksKey, queryFn: () => answered(api.GET("/api/finance/books")), ...keptForReturn });
}
