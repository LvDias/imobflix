import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import { propertiesKey, type PropertyFilters } from "../../shared/api/use-properties";

const maxResults = 5;

async function find(filters: PropertyFilters, signal: AbortSignal) {
  const query = { ...filters, without_anonymized: true, per_page: maxResults };
  const { data, error, response } = await api.GET("/api/properties", { params: { query }, signal });
  if (!data) throw new ApiError(response, error);
  return data;
}

// Of every situation, the ones on the market first. Without `status` the API gives only these.
// An anonymized property is left out by the server, so that the total does not count it: no deal can take one.
export function usePropertySearch(text: string, enabled: boolean) {
  return useQuery({
    queryKey: [...propertiesKey, "search", text],
    queryFn: async ({ signal }) => {
      const [onMarket, all] = await Promise.all([find({ text }, signal), find({ text, status: "all" }, signal)]);
      const first = new Set(onMarket.data.map(({ id }) => id));
      const others = all.data.filter(({ id }) => !first.has(id));
      return { total: all.meta.total, rows: [...onMarket.data, ...others].slice(0, maxResults) };
    },
    enabled,
    placeholderData: keepPreviousData,
    gcTime: 0,
  });
}
