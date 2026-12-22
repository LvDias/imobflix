import { useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";

export function useSubscription() {
  return useQuery({
    queryKey: ["subscription"],
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/subscription");
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}
