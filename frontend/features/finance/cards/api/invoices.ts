import { queryOptions, useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answered } from "../../shared/api/answered";
import { financeKey } from "../../shared/api/use-books";
import { keepWithinBook } from "../../shared/components/finance-block";

type Schemas = components["schemas"];

export type CardUsage = Schemas["CardUsageDto"];
export type Invoice = Schemas["InvoiceDto"];
export type InvoiceSummary = Schemas["InvoiceSummaryDto"];
export type InvoicePeriod = Schemas["InvoicePeriodDto"];
export type InvoicePayment = Schemas["InvoicePaymentDto"];
export type Entry = Schemas["EntryDto"];

export const cardUsageKey = (bookId: string) => [...financeKey(bookId), "card-usage"];

export function useCardUsage(bookId: string) {
  return useQuery({
    queryKey: cardUsageKey(bookId),
    queryFn: () => answered(api.GET("/api/finance/books/{book_id}/cards", { params: { path: { book_id: bookId } } })),
  });
}

const invoicePath = (book_id: string, id: string, closing_on: string) => ({
  params: { path: { book_id, id, closing_on } },
});

export const invoiceQuery = (bookId: string, cardId: string, closingOn: string) =>
  queryOptions({
    queryKey: [...financeKey(bookId), "invoice", cardId, closingOn],
    queryFn: () =>
      answered(
        api.GET("/api/finance/books/{book_id}/cards/{id}/invoices/{closing_on}", invoicePath(bookId, cardId, closingOn)),
      ),
  });

export function useInvoice(bookId: string, cardId: string, closingOn: string) {
  return useQuery({ ...invoiceQuery(bookId, cardId, closingOn), placeholderData: keepWithinBook(bookId) });
}

export const payInvoice = (bookId: string, cardId: string, closingOn: string, body: Schemas["PayInvoiceBody"]) =>
  answered(
    api.POST("/api/finance/books/{book_id}/cards/{id}/invoices/{closing_on}/payments", {
      ...invoicePath(bookId, cardId, closingOn),
      body,
    }),
  );

export const undoPayment = (book_id: string, id: string, payment_id: string) =>
  answered(
    api.DELETE("/api/finance/books/{book_id}/cards/{id}/invoice-payments/{payment_id}", {
      params: { path: { book_id, id, payment_id } },
    }),
  );

const entryPath = (book_id: string, id: string) => ({ params: { path: { book_id, id } } });

export function useEntryInvoice(bookId: string, entryId: string) {
  return useQuery({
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
