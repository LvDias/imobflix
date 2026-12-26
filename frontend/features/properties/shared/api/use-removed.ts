import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import { thenReread } from "@/components/shared/read-again";
import { answer } from "@/lib/api/answer";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { propertiesKey } from "./use-properties";

export type RemovedProperty = components["schemas"]["RemovedPropertyDto"];

export const removedPerPage = 20;

export function useRemovedProperties(page: number, perPage = removedPerPage) {
  return useQuery({
    queryKey: [...propertiesKey, "removed", page, perPage],
    queryFn: async ({ signal }) => {
      const query = { page, per_page: perPage };
      const { data, error, response } = await api.GET("/api/properties/removed", { params: { query }, signal });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    placeholderData: keepPreviousData,
  });
}

export function useRestore() {
  const queryClient = useQueryClient();
  return (id: string) =>
    thenReread(answer(api.POST("/api/properties/{id}/restoration", { params: { path: { id } } })), () =>
      queryClient.invalidateQueries({ queryKey: propertiesKey }),
    );
}
