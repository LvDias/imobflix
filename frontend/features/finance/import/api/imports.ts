import { keepPreviousData, queryOptions } from "@tanstack/react-query";
import { api } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { sendWithProgress } from "@/lib/api/send";
import { answered, answeredBody } from "../../shared/api/answered";
import { financeKey } from "../../shared/api/use-books";

type Schemas = components["schemas"];

export type StatementImport = Schemas["StatementImportDto"];
export type StatementLine = Schemas["StatementLineDto"];
export type StatementColumns = Schemas["StatementColumnsDto"];
export type ColumnsQuery = Omit<operations["registerStatementImport"]["parameters"]["query"], "account">;
export type Upload = { file: File; account: string; columns?: ColumnsQuery };

export const importQuery = (bookId: string, id: string) =>
  queryOptions({
    queryKey: [...financeKey(bookId), "statement-import", id],
    queryFn: () =>
      answered(
        api.GET("/api/finance/books/{book_id}/statement-imports/{id}", { params: { path: { book_id: bookId, id } } }),
      ),
    staleTime: Infinity,
  });

// Read again each time it opens: it is what an installment is chosen by.
export const awaitedQuery = (bookId: string, account: string, { text, page }: { text: string; page: number }) =>
  queryOptions({
    queryKey: [...financeKey(bookId), "entries", { awaited_in: account, text, page }],
    queryFn: () =>
      answeredBody(
        api.GET("/api/finance/books/{book_id}/entries", {
          params: { path: { book_id: bookId }, query: { awaited_in: account, text: text || undefined, page, per_page: 20 } },
        }),
      ),
    staleTime: 0,
    placeholderData: keepPreviousData,
  });

export const sendStatement = (
  bookId: string,
  { file, account, columns }: Upload,
  { onProgress, signal }: { onProgress: (fraction: number) => void; signal: AbortSignal },
) =>
  answered(
    api.POST("/api/finance/books/{book_id}/statement-imports", {
      params: { path: { book_id: bookId }, query: { account, ...columns } },
      body: "",
      bodySerializer: () => file,
      headers: { "Content-Type": "application/octet-stream" },
      fetch: sendWithProgress(onProgress),
      signal,
    }),
  );

export const confirmStatement = (bookId: string, id: string, lines: Schemas["ChosenLineBody"][]) =>
  answered(
    api.POST("/api/finance/books/{book_id}/statement-imports/{id}/confirmation", {
      params: { path: { book_id: bookId, id } },
      body: { lines },
    }),
  );
