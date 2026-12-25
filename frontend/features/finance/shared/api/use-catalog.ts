import { queryOptions, useQuery } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answered } from "./answered";
import { financeKey } from "./use-books";

type Schemas = components["schemas"];

export type Catalog = Schemas["CatalogDto"];
export type Category = Schemas["CategoryDto"];
export type Subcategory = Schemas["SubcategoryDto"];
export type Account = Schemas["AccountDto"];
export type Card = Schemas["CardDto"];

export const catalogQuery = (bookId: string) =>
  queryOptions({
    queryKey: [...financeKey(bookId), "catalog"],
    ...keptForReturn,
    queryFn: () => answered(api.GET("/api/finance/books/{book_id}/catalog", { params: { path: { book_id: bookId } } })),
  });

export const useCatalog = (bookId: string) => useQuery(catalogQuery(bookId));
