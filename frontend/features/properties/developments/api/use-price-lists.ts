import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { answer } from "@/lib/api/answer";
import { api, ApiError } from "@/lib/api/client";
import { joinPages, pages } from "@/lib/api/pages";
import type { components } from "@/lib/api/schema";
import { developmentKey, useDevelopmentWrites, type PriceListDetail } from "./use-developments";

type Schemas = components["schemas"];
export type PriceListTerms = Omit<Schemas["CorrectPriceListBody"], "catalog_version">;

const listsKey = (developmentId: string) => [...developmentKey(developmentId), "price-lists"];

export function usePriceLists(id: string) {
  return useInfiniteQuery({
    ...keptForReturn,
    queryKey: listsKey(id),
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/developments/{id}/price-lists", {
        params: { path: { id }, query: { page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: joinPages,
  });
}

export const readPriceList = (id: string, price_list_id: string, signal?: AbortSignal) =>
  answer(
    api.GET("/api/developments/{id}/price-lists/{price_list_id}", { params: { path: { id, price_list_id } }, signal }),
  );

export function usePriceList(id: string, listId: string) {
  return useQuery({
    queryKey: [...listsKey(id), listId],
    queryFn: ({ signal }) => readPriceList(id, listId, signal),
  });
}

// For the form, which starts from what the API has now and keeps it: nothing is left in the memory for the next one.
export function usePriceListToEdit(id: string, listId: string | undefined, enabled: boolean) {
  return useQuery({
    queryKey: [...listsKey(id), listId, "to-edit"],
    queryFn: ({ signal }) => (listId ? readPriceList(id, listId, signal) : null),
    enabled,
    gcTime: 0,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
  });
}

export function usePriceListChanges(id: string, listId: string) {
  return useInfiniteQuery({
    queryKey: [...listsKey(id), listId, "changes"],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/developments/{id}/price-lists/{price_list_id}/changes", {
        params: { path: { id, price_list_id: listId }, query: { page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    // The API gives these rows no id. One correction has at most one row for each floor plan, and one for the days.
    select: (loaded) =>
      joinPages({
        pages: loaded.pages.map(({ data, meta }) => ({
          meta,
          data: data.map((row) => ({ ...row, id: [row.changed_at, row.floor_plan_name].join() })),
        })),
      }),
  });
}

export function usePriceListWrites(id: string) {
  const { refresh } = useDevelopmentWrites();

  async function thenRefresh(call: Promise<PriceListDetail>) {
    const list = await call;
    await refresh(id);
    return list;
  }

  return {
    add: (body: Schemas["SavePriceListBody"]) =>
      thenRefresh(answer(api.POST("/api/developments/{id}/price-lists", { params: { path: { id } }, body }))),
    correct: (listId: string, body: Schemas["CorrectPriceListBody"]) =>
      thenRefresh(
        answer(
          api.PUT("/api/developments/{id}/price-lists/{price_list_id}", {
            params: { path: { id, price_list_id: listId } },
            body,
          }),
        ),
      ),
    async remove(listId: string, catalog_version: number) {
      const { error, response } = await api.DELETE("/api/developments/{id}/price-lists/{price_list_id}", {
        params: { path: { id, price_list_id: listId }, query: { catalog_version } },
      });
      if (!response.ok) throw new ApiError(response, error);
      await refresh(id);
    },
  };
}
