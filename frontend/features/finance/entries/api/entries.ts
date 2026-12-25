import { useQuery } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { api } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { answered, answeredBody } from "../../shared/api/answered";
import type { Entry } from "../../shared/api/entry-invoice";
import { financeKey } from "../../shared/api/use-books";
import { keepWithinBook } from "../../shared/components/finance-block";

type Schemas = components["schemas"];

export type EntryQuery = NonNullable<operations["listEntries"]["parameters"]["query"]>;
export type EntryList = Schemas["EntryListResponse"];
export type EntryStatus = Schemas["EntryStatusDto"];
export type PaymentMethod = Schemas["PaymentMethodDto"];
export type Frequency = Schemas["FrequencyDto"];
export type EntryFields = Omit<Schemas["UpdateEntryBody"], "version">;

export const entriesPerPage = 20;

export function useEntries(bookId: string, query: EntryQuery) {
  return useQuery({
    queryKey: [...financeKey(bookId), "entries", query],
    ...keptForReturn,
    queryFn: () =>
      answeredBody(
        api.GET("/api/finance/books/{book_id}/entries", {
          params: { path: { book_id: bookId }, query: { ...query, per_page: entriesPerPage } },
        }),
      ),
    placeholderData: keepWithinBook(bookId),
  });
}

export const registerEntry = (bookId: string, body: Schemas["RegisterEntryBody"]) =>
  answered(api.POST("/api/finance/books/{book_id}/entries", { params: { path: { book_id: bookId } }, body }));

const entryPath = (book_id: string, { id }: Entry) => ({ path: { book_id, id } });

export const updateEntry = (bookId: string, entry: Entry, fields: EntryFields) =>
  answered(
    api.PUT("/api/finance/books/{book_id}/entries/{id}", {
      params: entryPath(bookId, entry),
      body: { ...fields, version: entry.version },
    }),
  );

export const settleEntry = (bookId: string, entry: Entry, date: string) =>
  answered(
    api.POST("/api/finance/books/{book_id}/entries/{id}/settlement", {
      params: entryPath(bookId, entry),
      body: { version: entry.version, date },
    }),
  );

export type RemovalScope = "one" | "following";

export const removeEntry = (bookId: string, entry: Entry, scope: RemovalScope) =>
  answered(
    api.DELETE("/api/finance/books/{book_id}/entries/{id}", {
      params: { ...entryPath(bookId, entry), query: { version: entry.version, scope } },
    }),
  );

export function fieldsOf(entry: Entry): EntryFields {
  return {
    date: entry.date,
    description: entry.description,
    category: entry.category.id,
    subcategory: entry.subcategory?.id ?? null,
    payment_method: entry.payment_method,
    account: entry.account?.id ?? null,
    card: entry.card?.id ?? null,
    amount: entry.amount,
    status: entry.status,
    frequency: entry.frequency,
    note: entry.note ?? null,
  };
}
