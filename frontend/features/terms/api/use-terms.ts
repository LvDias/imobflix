import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";

// The number of the last version the person accepted.
export function useLastAcceptedTerms(enabled: boolean) {
  return useQuery({
    queryKey: ["terms-acceptances", "last"],
    enabled,
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/me/terms-acceptances", {
        params: { query: { page: 1, per_page: 1 } },
      });
      if (!data) throw new ApiError(response, error);
      return data.data[0]?.version ?? null;
    },
  });
}

// `version` is the one this page drew. Fails at once without a connection: an acceptance never goes out later by itself.
export function useAcceptTerms() {
  const client = useQueryClient();
  return useMutation({
    networkMode: "always",
    mutationFn: async (version: string) => {
      const { error, response } = await api.POST("/api/me/terms-acceptances", { body: { version, accepted: true } });
      if (!response.ok) throw new ApiError(response, error);
    },
    // A newer version may have come: the answer waits for it, so the page says one thing only.
    onError: () => client.invalidateQueries({ queryKey: currentUserKey }),
  });
}

// Not an acceptance: it only stops showing the version that asks for nothing.
export function useDismissTermsNotice() {
  const client = useQueryClient();
  return useMutation({
    networkMode: "always",
    mutationFn: async (version: string) => {
      const { error, response } = await api.POST("/api/me/terms-notices", { body: { version } });
      if (!response.ok) throw new ApiError(response, error);
    },
    onSuccess: () =>
      client.setQueryData<components["schemas"]["CurrentUserDto"]>(
        currentUserKey,
        (user) => user && { ...user, terms_notice: null },
      ),
  });
}
