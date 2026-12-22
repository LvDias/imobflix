import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api/client";
import { SignUpError } from "./session";

export function useAccountEntry(enabled: boolean) {
  return useQuery({
    queryKey: ["sign-up", "account-entry"],
    enabled,
    queryFn: async () => {
      const me = await api.GET("/api/me");
      if (me.response.status === 401) return null;
      if (!me.data) throw new SignUpError(me.response, me.error);
      if (me.data.data.workspace) return "/";
      const invitation = await fetch(new URL("/api/opened-invitation", window.location.origin));
      if (invitation.ok) return "/convite";
      if (invitation.status === 404) return "/criar-conta";
      throw new SignUpError(invitation);
    },
  });
}
