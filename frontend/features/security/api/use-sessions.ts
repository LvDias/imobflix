import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type Session = components["schemas"]["SessionDto"];

export const sessionsPerPage = 20;
export const sessionsKey = ["sessions"];

export function useSessions(page: number) {
  return useQuery({
    queryKey: [...sessionsKey, page],
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/sessions", {
        params: { query: { page, per_page: sessionsPerPage } },
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    placeholderData: keepPreviousData,
  });
}

export function useReloadSessions() {
  const queryClient = useQueryClient();
  return () => queryClient.invalidateQueries({ queryKey: sessionsKey });
}

export function useEndSession(id: string) {
  return useMutation({
    networkMode: "always",
    mutationFn: async () => {
      const { data, error, response } = await api.DELETE("/api/sessions/{id}", { params: { path: { id } } });
      if (!data) throw new ApiError(response, error);
    },
  });
}

export function useEndAllSessions() {
  return useMutation({
    networkMode: "always",
    mutationFn: async () => {
      const { error, response } = await api.DELETE("/api/sessions");
      if (!response.ok) throw new ApiError(response, error);
    },
  });
}
