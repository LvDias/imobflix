import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { removedOrGone } from "@/components/shared/lost-write";
import { api, ApiError } from "@/lib/api/client";
import { readWhole, wholePage } from "@/lib/api/pages";
import type { components } from "@/lib/api/schema";

export type Session = components["schemas"]["SessionDto"];

export const sessionsPerPage = 20;
export const sessionsKey = ["sessions"];
export const endSessionKey = ["end-session"];

async function readSessions(page: number, per_page: number, signal?: AbortSignal) {
  const { data, error, response } = await api.GET("/api/sessions", { params: { query: { page, per_page } }, signal });
  if (!data) throw new ApiError(response, error);
  return data;
}

export function useSessions(page: number) {
  return useQuery({
    queryKey: [...sessionsKey, page],
    queryFn: () => readSessions(page, sessionsPerPage),
    placeholderData: keepPreviousData,
  });
}

export function useReloadSessions() {
  const queryClient = useQueryClient();
  return () => queryClient.invalidateQueries({ queryKey: sessionsKey });
}

export function useEndSession(id: string) {
  return useMutation({
    mutationKey: endSessionKey,
    networkMode: "always",
    mutationFn: async () => {
      const request = api.DELETE("/api/sessions/{id}", { params: { path: { id } } }).then(({ data, error, response }) => {
        if (!data) throw new ApiError(response, error);
      });
      await removedOrGone(request, id, (signal) => readWhole((page) => readSessions(page, wholePage, signal)));
    },
  });
}

export function useEndAllSessions() {
  return useMutation({
    mutationKey: endSessionKey,
    networkMode: "always",
    mutationFn: async () => {
      const { error, response } = await api.DELETE("/api/sessions");
      if (!response.ok) throw new ApiError(response, error);
    },
  });
}
