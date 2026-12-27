import { useQuery } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answered, answeredBody } from "../../shared/api/answered";
import { financeKey } from "../../shared/api/use-books";
import { keepWithinBook } from "../../shared/components/finance-block";

type Schemas = components["schemas"];

export type ConfirmedImport = Schemas["ConfirmedImportDto"];
export type ImportedEntry = Schemas["ImportedEntryDto"];

export const importsPerPage = 20;

export function useConfirmedImports(bookId: string, page: number) {
  return useQuery({
    queryKey: [...financeKey(bookId), "confirmed-imports", page],
    ...keptForReturn,
    queryFn: () =>
      answeredBody(
        api.GET("/api/finance/books/{book_id}/confirmed-imports", {
          params: { path: { book_id: bookId }, query: { page, per_page: importsPerPage } },
        }),
      ),
    placeholderData: keepWithinBook(bookId),
  });
}

// Never what was read the last time it opened: it is what the person decides by.
export function useConfirmedImport(bookId: string, id: string) {
  return useQuery({
    queryKey: [...financeKey(bookId), "confirmed-import", id],
    queryFn: () =>
      answered(
        api.GET("/api/finance/books/{book_id}/confirmed-imports/{id}", { params: { path: { book_id: bookId, id } } }),
      ),
    staleTime: 0,
    gcTime: 0,
  });
}

export const undoImport = (book_id: string, id: string) =>
  answered(api.POST("/api/finance/books/{book_id}/confirmed-imports/{id}/undoing", { params: { path: { book_id, id } } }));
