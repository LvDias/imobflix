import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { mineKey } from "./use-record";

type Schemas = components["schemas"];

export type RequestToAnswer = Schemas["RequestToAnswerDto"];

export const requestsToAnswerPerPage = 20;

// Read again with the page of the departure: an answer changes both.
export function useRequestsToAnswer(page = 1) {
  return useQuery({
    queryKey: [...mineKey, "to-answer", page],
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/me/requests-to-answer", {
        params: { query: { page, per_page: requestsToAnswerPerPage } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    placeholderData: keepPreviousData,
  });
}

// Only in the account that asks, which has to be the active one.
export async function contestErasure(id: string, body: Schemas["ContestErasureBody"]) {
  const { error, response } = await api.POST("/api/erasure-requests/{id}/contest", { params: { path: { id } }, body });
  if (!response.ok) throw new ApiError(response, error);
}
