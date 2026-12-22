import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type DealPlace = Omit<components["schemas"]["PlaceDealBody"], "version">;

export async function placeDeal({ id, version }: { id: string; version: number }, place: DealPlace) {
  const { data, error, response } = await api.POST("/api/deals/{id}/place", {
    params: { path: { id } },
    body: { ...place, version },
  });
  if (!data) throw new ApiError(response, error);
  return data.data;
}
