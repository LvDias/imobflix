import { useQuery } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answered, answeredBody } from "../../shared/api/answered";
import { financeKey } from "../../shared/api/use-books";

type Schemas = components["schemas"];

export type Asset = Schemas["AssetDto"];
export type AssetFields = Schemas["AssetFields"];
export type NetWorth = Schemas["NetWorthDto"];

const inBook = (book_id: string) => ({ params: { path: { book_id } } });

export function useNetWorth(bookId: string) {
  return useQuery({
    queryKey: [...financeKey(bookId), "net-worth"],
    queryFn: () => answered(api.GET("/api/finance/books/{book_id}/net-worth", inBook(bookId))),
  });
}

export function useAssets(bookId: string) {
  return useQuery({
    queryKey: [...financeKey(bookId), "assets"],
    ...keptForReturn,
    queryFn: () => answeredBody(api.GET("/api/finance/books/{book_id}/assets", inBook(bookId))),
  });
}

export function saveAsset(book_id: string, opened: Asset | undefined, fields: AssetFields, action_id: string) {
  if (!opened) {
    return answered(
      api.POST("/api/finance/books/{book_id}/assets", { ...inBook(book_id), body: { ...fields, action_id } }),
    );
  }
  return answered(
    api.PUT("/api/finance/books/{book_id}/assets/{id}", {
      params: { path: { book_id, id: opened.id } },
      body: { ...fields, version: opened.version },
    }),
  );
}

export const removeAsset = (book_id: string, { id, version }: Asset) =>
  answered(
    api.DELETE("/api/finance/books/{book_id}/assets/{id}", { params: { path: { book_id, id }, query: { version } } }),
  );
