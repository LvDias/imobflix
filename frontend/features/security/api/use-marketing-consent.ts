import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { marketingConsentVersion } from "@/lib/legal";

export type MarketingConsent = components["schemas"]["MarketingConsentDto"];

const marketingKey = ["marketing-consent"];

export function useMarketingConsent() {
  return useQuery({
    queryKey: marketingKey,
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/marketing-consent");
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}

export function useSaveMarketingConsent() {
  const queryClient = useQueryClient();
  return useMutation({
    networkMode: "always",
    mutationFn: async (granted: boolean) => {
      const { data, error, response } = await api.PUT("/api/marketing-consent", {
        body: { granted, version: marketingConsentVersion },
      });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
    onSuccess: async (consent) => {
      await queryClient.cancelQueries({ queryKey: marketingKey });
      queryClient.setQueryData<MarketingConsent>(marketingKey, consent);
    },
    onError: () => void queryClient.invalidateQueries({ queryKey: marketingKey }),
  });
}
