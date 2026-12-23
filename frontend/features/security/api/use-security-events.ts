import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type SecurityEvent = components["schemas"]["SecurityEventDto"];

export const eventsPerPage = 20;

export function useSecurityEvents(page: number) {
  return useQuery({
    queryKey: ["security-events", page],
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/me/security-events", {
        params: { query: { page, per_page: eventsPerPage } },
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    refetchOnMount: "always",
    placeholderData: keepPreviousData,
  });
}
