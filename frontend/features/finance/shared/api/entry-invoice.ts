import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answered } from "./answered";
import { financeKey } from "./use-books";

export type Entry = components["schemas"]["EntryDto"];
export type InvoicePeriod = components["schemas"]["InvoicePeriodDto"];

const entryPath = (book_id: string, id: string) => ({ params: { path: { book_id, id } } });

export function useEntryInvoice(bookId: string, entryId: string, enabled = true) {
  return useQuery({
    enabled,
    queryKey: [...financeKey(bookId), "entry-invoice", entryId],
    queryFn: () => answered(api.GET("/api/finance/books/{book_id}/entries/{id}/invoice", entryPath(bookId, entryId))),
  });
}

export const moveEntry = (bookId: string, entryId: string, closing_on: string) =>
  answered(
    api.PUT("/api/finance/books/{book_id}/entries/{id}/invoice", {
      ...entryPath(bookId, entryId),
      body: { closing_on },
    }),
  );
