import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useRef } from "react";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type OpenedInvitation = components["schemas"]["OpenedInvitationDto"];
type Joining = Pick<OpenedInvitation, "workspace_name" | "workspace_kind" | "role">;
export type TeamInvitation = OpenedInvitation & { [Key in keyof Joining]-?: NonNullable<Joining[Key]> };

// The other kind is only to create an account of their own, and names neither the account that invited nor a role.
export const isToJoin = (invitation: OpenedInvitation): invitation is TeamInvitation => invitation.kind === "member";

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
      // The link is sent once: again, it would put this invitation over one opened in another tab.
      const { data, error, response } = linkToken.current
        ? await api.POST("/api/opened-invitation", { body: { token: linkToken.current } })
        : await api.GET("/api/opened-invitation");
      if (!data) throw new ApiError(response, error);
      linkToken.current = undefined;
      return data.data;
    },
  });
}

export function useAcceptInvitation() {
  return useMutation({
    mutationFn: async (body: components["schemas"]["AcceptInvitationBody"]) => {
      const { data, error, response } = await api.POST("/api/opened-invitation/accept", { body });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}

// The browser keeps one invitation, the last one opened. Another than the one shown is not forgotten, but returned.
export function useDismissInvitation() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (shownId: string) => {
      const { data: kept, error: failure, response: read } = await api.GET("/api/opened-invitation");
      if (!kept && read.status !== 404 && read.status !== 409) throw new ApiError(read, failure);
      if (kept && kept.data.id !== shownId) {
        queryClient.setQueriesData({ queryKey: ["opened-invitation"] }, kept.data);
        return kept.data;
      }
      const { error, response } = await api.DELETE("/api/opened-invitation");
      if (!response.ok) throw new ApiError(response, error);
    },
  });
}
