import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { securityFormKey } from "./use-security";
import { twoFactorKey } from "./use-two-factor";

export type AccountExport = components["schemas"]["AccountExportDto"];
type Identity = components["schemas"]["AccountExportBody"];

const accountExportKey = ["account-export"];
const pollMs = 10_000;

export function useAccountExport() {
  return useQuery({
    queryKey: accountExportKey,
    gcTime: 0,
    refetchOnMount: "always",
    refetchInterval: (query) => (query.state.data?.file?.status === "preparing" ? pollMs : false),
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/account-export");
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}

export function useRequestAccountExport() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationKey: securityFormKey,
    networkMode: "always",
    gcTime: 0,
    mutationFn: async (body: Identity) => {
      const { data, error, response } = await api.POST("/api/account-export", { body });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
    onSuccess: async (asked) => {
      await queryClient.cancelQueries({ queryKey: accountExportKey });
      queryClient.setQueryData<AccountExport>(accountExportKey, asked);
    },
    // A code may have been spent.
    onSettled: () => void queryClient.invalidateQueries({ queryKey: twoFactorKey }),
    onError: () => void queryClient.invalidateQueries({ queryKey: accountExportKey }),
  });
}

export function useDownloadAccountExport() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationKey: securityFormKey,
    networkMode: "always",
    gcTime: 0,
    mutationFn: async (body: Identity) => {
      const { data, error, response } = await api.POST("/api/account-export/download", { body, parseAs: "blob" });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    onSettled: () => void queryClient.invalidateQueries({ queryKey: twoFactorKey }),
    onError: () => void queryClient.invalidateQueries({ queryKey: accountExportKey }),
  });
}
