import { useMutation, useQuery } from "@tanstack/react-query";
import { useCallback, useEffect, useRef } from "react";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type OpenedInvitation = components["schemas"]["OpenedInvitationDto"];

function takeTokenFromUrl() {
  const token = new URLSearchParams(window.location.hash.slice(1)).get("token");
  if (window.location.hash) window.history.replaceState(null, "", window.location.pathname);
  return token;
}

export function useOpenedInvitation(userId: string | null | undefined) {
  const linkToken = useRef<string>(undefined);
  const takeToken = useCallback(() => {
    linkToken.current = takeTokenFromUrl() ?? linkToken.current;
  }, []);

  useEffect(() => {
    const afterRouterStarts = setTimeout(takeToken);
    return () => clearTimeout(afterRouterStarts);
  }, [takeToken]);

  return useQuery({
    queryKey: ["opened-invitation", userId],
    enabled: userId !== undefined,
    staleTime: Infinity,
    queryFn: async () => {
      takeToken();
      const { data, error, response } = linkToken.current
        ? await api.POST("/api/opened-invitation", { body: { token: linkToken.current } })
        : await api.GET("/api/opened-invitation");
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}

export function useAcceptInvitation() {
  return useMutation({
    mutationFn: async (rule: components["schemas"]["RuleAnswerBody"] | undefined) => {
      const { data, error, response } = await api.POST("/api/opened-invitation/accept", rule && { body: { rule } });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}

export function useDismissInvitation() {
  return useMutation({
    mutationFn: async () => {
      const { error, response } = await api.DELETE("/api/opened-invitation");
      if (!response.ok) throw new ApiError(response, error);
    },
  });
}
