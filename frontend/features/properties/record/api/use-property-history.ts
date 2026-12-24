import { useInfiniteQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import { joinPages, pages, type Page } from "@/lib/api/pages";
import type { components } from "@/lib/api/schema";
import { propertyKey } from "../../shared/api/use-properties";

type Schemas = components["schemas"];

export type HistoryEntry = Schemas["PropertyHistoryDto"];
export type PriceChange = Schemas["PropertyPriceChangeDto"];

// The API gives these rows no id. In one instant there is at most one row of each kind, and one price of each kind.
const withIds = <Row extends object>(loaded: { pages: Page<Row>[] }, idOf: (row: Row) => (string | undefined)[]) =>
  joinPages({
    pages: loaded.pages.map(({ data, meta }) => ({ meta, data: data.map((row) => ({ ...row, id: idOf(row).join() })) })),
  });

export function usePropertyHistory(id: string) {
  return useInfiniteQuery({
    queryKey: [...propertyKey(id), "history"],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/properties/{id}/history", {
        params: { path: { id }, query: { page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: (loaded) => withIds(loaded, ({ changed_at, kind, price }) => [changed_at, kind, price?.kind]),
  });
}

export function usePriceChanges(id: string) {
  return useInfiniteQuery({
    queryKey: [...propertyKey(id), "prices"],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/properties/{id}/price-changes", {
        params: { path: { id }, query: { page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: (loaded) => withIds(loaded, ({ changed_at, kind }) => [changed_at, kind]),
  });
}
