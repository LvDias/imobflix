import { skipToken, useQuery } from "@tanstack/react-query";

export type BookKind = "business" | "personal";
export type Book = { id: string; name: string; kind: BookKind };

export const financeKey = (scope: string) => ["finance", scope];
export const booksKey = financeKey("books");

export function useBooks() {
  return useQuery<Book[]>({ queryKey: booksKey, queryFn: skipToken });
}
