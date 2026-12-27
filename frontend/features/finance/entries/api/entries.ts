import { useQuery, type QueryClient } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { api, ApiError } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { answered, answeredBody } from "../../shared/api/answered";
import type { Entry } from "../../shared/api/entry-invoice";
import { booksKey, financeKey } from "../../shared/api/use-books";
import { keepWithinBook } from "../../shared/components/finance-block";

type Schemas = components["schemas"];

export type EntryQuery = NonNullable<operations["listEntries"]["parameters"]["query"]>;
export type EntryList = Schemas["EntryListResponse"];
export type EntryStatus = Schemas["EntryStatusDto"];
export type PaymentMethod = Schemas["PaymentMethodDto"];
export type Frequency = Schemas["FrequencyDto"];
export type EntryFields = Omit<Schemas["UpdateEntryBody"], "version">;

export const entriesPerPage = 20;

// A list of the one entry. Not found, it may be the book that is gone, so the books are read again.
async function listOfOne(client: QueryClient, book_id: string, id: string): Promise<EntryList> {
  const { data, error, response } = await api.GET("/api/finance/books/{book_id}/entries/{id}", {
    params: { path: { book_id, id } },
  });
  if (!data && response.status !== 404) throw new ApiError(response, error);
  if (!data) void client.invalidateQueries({ queryKey: booksKey });
  const entries = data ? [data.data] : [];
  const totals = { income: 0, expense: 0, investment: 0, redemption: 0, contribution: 0, withdrawal: 0 };
  for (const { amount, group, status } of entries) if (status !== "cancelled") totals[group] = amount;
  return { data: entries, meta: { page: 1, per_page: entriesPerPage, total: entries.length }, totals };
}

/** With `entryId`, only that entry, whatever the query asks. */
export function useEntries(bookId: string, query: EntryQuery, entryId?: string) {
  return useQuery({
    queryKey: [...financeKey(bookId), "entries", entryId || query],
    ...keptForReturn,
    queryFn: ({ client }) =>
      entryId
        ? listOfOne(client, bookId, entryId)
        : answeredBody(
            api.GET("/api/finance/books/{book_id}/entries", {
              params: { path: { book_id: bookId }, query: { ...query, per_page: entriesPerPage } },
            }),
          ),
    placeholderData: keepWithinBook(bookId),
  });
}

export const downloadLimit = 5_000;
const downloadPage = 100;

/**
 * Every entry of the filter. Each page but the last is read twice: equal before and after the last one, they are the list
 * of that moment, with no entry missing or repeated.
 */
export async function readAllEntries(bookId: string, query: EntryQuery, signal: AbortSignal): Promise<Entry[] | "changed" | "too-many"> {
  const read = (page: number) =>
    answeredBody(
      api.GET("/api/finance/books/{book_id}/entries", {
        params: { path: { book_id: bookId }, query: { ...query, page, per_page: downloadPage } },
        signal,
      }),
    );
  const first = await read(1);
  const { total } = first.meta;
  if (total > downloadLimit) return "too-many";
  const pages = [first];
  for (let page = 2; page <= Math.ceil(total / downloadPage); page++) pages.push(await read(page));
  for (const [index, before] of pages.slice(0, -1).entries()) {
    if (JSON.stringify(await read(index + 1)) !== JSON.stringify(before)) return "changed";
  }
  const entries = pages.flatMap(({ data }) => data);
  return total > 0 && entries.length === total ? entries : "changed";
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
