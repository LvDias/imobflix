import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { api, ApiError } from "@/lib/api/client";

const queryKey = ["customers", "has-no-contacts"];

export function useHasNoContacts(enabled: boolean) {
  return useQuery({
    queryKey,
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/contacts", { params: { query: { per_page: 1 } }, signal });
      if (!data) throw new ApiError(response, error);
      return data.meta.total === 0;
    },
    enabled,
  });
}

// Once there is a deal, it is not asked again until one is saved: the page asks this each time that it opens.
export function useHasNoDeals(enabled: boolean) {
  return useQuery({
    queryKey: ["customers", "has-no-deals"],
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/deals", { params: { query: { per_page: 1 } }, signal });
      if (!data) throw new ApiError(response, error);
      return data.meta.total === 0;
    },
    staleTime: ({ state }) => (state.data === false ? Infinity : 0),
    enabled,
  });
}

// Whether a form can skip the search. Decided once, with what is already known: the fields never change under who types.
export function useStartsWithNobody() {
  const client = useQueryClient();
  const [nobody] = useState(() => {
    const state = client.getQueryState<boolean>(queryKey);
    return state?.data === true && !state.isInvalidated;
  });
  return nobody;
}
