import { api, ApiError } from "@/lib/api/client";
import type { PropertyFilters } from "../../shared/api/use-properties";

async function find(filters: PropertyFilters, per_page: number, signal: AbortSignal) {
  const query = { ...filters, without_anonymized: true, per_page };
  const { data, error, response } = await api.GET("/api/properties", { params: { query }, signal });
  if (!data) throw new ApiError(response, error);
  return data;
}

// Of every situation, the ones on the market first. Without `status` the API gives only these.
// An anonymized property is left out by the server, so that the total does not count it: no deal can take one.
export async function findProperties(text: string, max: number, signal: AbortSignal) {
  const [onMarket, all] = await Promise.all([find({ text }, max, signal), find({ text, status: "all" }, max, signal)]);
  const first = new Set(onMarket.data.map(({ id }) => id));
  const others = all.data.filter(({ id }) => !first.has(id));
  return { total: all.meta.total, rows: [...onMarket.data, ...others].slice(0, max) };
}
