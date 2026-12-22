import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answered } from "../../shared/api/answered";
import type { Account, Card, Category, Subcategory } from "../../shared/api/use-catalog";

type Schemas = components["schemas"];

const inBook = (book_id: string) => ({ params: { path: { book_id } } });
const record = (book_id: string, id: string) => ({ params: { path: { book_id, id } } });

export function saveAccount(bookId: string, opened: Account | undefined, body: Schemas["RegisterAccountBody"]) {
  if (!opened) return answered(api.POST("/api/finance/books/{book_id}/accounts", { ...inBook(bookId), body }));
  return answered(
    api.PUT("/api/finance/books/{book_id}/accounts/{id}", {
      ...record(bookId, opened.id),
      body: { ...body, version: opened.version },
    }),
  );
}

export function saveCard(bookId: string, opened: Card | undefined, body: Schemas["RegisterCardBody"]) {
  if (!opened) return answered(api.POST("/api/finance/books/{book_id}/cards", { ...inBook(bookId), body }));
  return answered(
    api.PUT("/api/finance/books/{book_id}/cards/{id}", {
      ...record(bookId, opened.id),
      body: { ...body, external_reference: opened.external_reference, version: opened.version },
    }),
  );
}

export function saveCategory(bookId: string, opened: Category | undefined, body: Schemas["RegisterCategoryBody"]) {
  if (!opened) return answered(api.POST("/api/finance/books/{book_id}/categories", { ...inBook(bookId), body }));
  return answered(
    api.PUT("/api/finance/books/{book_id}/categories/{id}", {
      ...record(bookId, opened.id),
      body: { ...body, external_reference: opened.external_reference, version: opened.version },
    }),
  );
}

export function saveSubcategory(
  bookId: string,
  opened: Subcategory | undefined,
  body: Schemas["RegisterSubcategoryBody"],
) {
  if (!opened) return answered(api.POST("/api/finance/books/{book_id}/subcategories", { ...inBook(bookId), body }));
  return answered(
    api.PUT("/api/finance/books/{book_id}/subcategories/{id}", {
      ...record(bookId, opened.id),
      body: { ...body, version: opened.version },
    }),
  );
}

export const removeAccount = (bookId: string, id: string) =>
  answered(api.DELETE("/api/finance/books/{book_id}/accounts/{id}", record(bookId, id)));

export const removeCard = (bookId: string, id: string) =>
  answered(api.DELETE("/api/finance/books/{book_id}/cards/{id}", record(bookId, id)));

export const removeCategory = (bookId: string, id: string) =>
  answered(api.DELETE("/api/finance/books/{book_id}/categories/{id}", record(bookId, id)));

export const removeSubcategory = (bookId: string, id: string) =>
  answered(api.DELETE("/api/finance/books/{book_id}/subcategories/{id}", record(bookId, id)));
