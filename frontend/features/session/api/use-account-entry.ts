import { useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";

export function useAccountEntry(enabled: boolean) {
  return useQuery({
    queryKey: ["account-entry"],
    enabled,
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/opened-invitation");
      if (data) return "/convite";
      if (response.status === 404) return "/criar-conta";
      throw new ApiError(response, error);
    },
  });
}
