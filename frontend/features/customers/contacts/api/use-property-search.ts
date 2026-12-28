import { useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { readAgain, rereadAfter } from "@/components/shared/read-again";
import { joinPages, pages } from "@/features/customers/shared/api/pages";
import { canMatch } from "@/features/customers/shared/components/search-text";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type StoredSearch = Schemas["StoredPropertySearchDto"];
export type MatchingProperty = Schemas["MatchingPropertyDto"];

const searchKey = (contactId: string) => ["customers", "property-search", contactId];

export function usePropertySearch(contactId: string) {
  return useQuery({
    ...keptForReturn,
    queryKey: searchKey(contactId),
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/contacts/{id}/property-search", {
        params: { path: { id: contactId } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data.data ?? null;
    },
  });
}

// The version is in the key: the reasons on the screen are always of the search that brought the list.
export function useMatchingProperties(contactId: string, stored: StoredSearch | null | undefined) {
  return useInfiniteQuery({
    queryKey: ["customers", "matching-properties", contactId, stored?.version],
    enabled: Boolean(stored && canMatch(stored.search)),
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/contacts/{id}/matching-properties", {
        params: { path: { id: contactId }, query: { page: pageParam, per_page: 10 } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: joinPages,
  });
}

export function usePropertySearchWrites(contactId: string) {
  const queryClient = useQueryClient();
  const queryKey = searchKey(contactId);
  return {
    async save(body: Schemas["SavePropertySearchBody"]) {
      const { error, response } = await api.PUT("/api/contacts/{id}/property-search", {
        params: { path: { id: contactId } },
        body,
      });
      if (!response.ok) throw new ApiError(response, error);
      void queryClient.invalidateQueries({ queryKey: ["customers", "matching-contacts"] });
      await rereadAfter(() => queryClient.invalidateQueries({ queryKey }));
    },
    reload: () => readAgain<StoredSearch | null>(queryClient, queryKey),
  };
}
