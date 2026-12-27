import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type MorningEmail = components["schemas"]["MorningEmailDto"];

const morningEmailKey = ["morning-email"];

export function useMorningEmail() {
  return useQuery({
    queryKey: morningEmailKey,
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/me/morning-email");
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}

export function useSaveMorningEmail() {
  const queryClient = useQueryClient();
  return useMutation({
    networkMode: "always",
    mutationFn: async (enabled: boolean) => {
      const { data, error, response } = await api.PUT("/api/me/morning-email", { body: { enabled } });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
    onSuccess: async (saved) => {
      await queryClient.cancelQueries({ queryKey: morningEmailKey });
      queryClient.setQueryData<MorningEmail>(morningEmailKey, saved);
    },
    onError: () => void queryClient.invalidateQueries({ queryKey: morningEmailKey }),
  });
}
