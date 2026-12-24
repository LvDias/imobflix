import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { useCurrentUser } from "@/lib/session";
import { securityFormKey } from "./use-security";
import { twoFactorKey } from "./use-two-factor";

const dataCopyKey = ["data-copy"];

export function useDataCopy() {
  return useQuery({
    queryKey: dataCopyKey,
    networkMode: "always",
    gcTime: 0,
    refetchOnMount: "always",
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/me/data-copy");
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}

export function useDownloadOwnData() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationKey: securityFormKey,
    networkMode: "always",
    gcTime: 0,
    mutationFn: async (body: components["schemas"]["DownloadOwnDataBody"]) => {
      const { data, error, response } = await api.POST("/api/me/data-copy", { body, parseAs: "blob" });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    // Two steps may have been turned on or off in another tab, and a code may have been spent.
    onSettled: () => void queryClient.invalidateQueries({ queryKey: twoFactorKey }),
    onError: (error) => {
      if (error instanceof ApiError && error.detail?.code === "data_copy_on_hold") {
        void queryClient.invalidateQueries({ queryKey: dataCopyKey });
      }
    },
  });
}

export function useHasConversations() {
  const hasAccount = Boolean(useCurrentUser().data?.workspace);
  const { data } = useQuery({
    queryKey: ["has-assistant-conversations"],
    enabled: hasAccount,
    retry: false,
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/assistant/conversations", {
        params: { query: { page: 1, per_page: 1 } },
      });
      if (!data) throw new ApiError(response, error);
      return data.meta.total > 0;
    },
  });
  return data === true;
}
