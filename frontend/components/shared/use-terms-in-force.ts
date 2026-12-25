import { useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";

export function useTermsInForce(enabled = true) {
  return useQuery({
    queryKey: ["terms"],
    networkMode: "always",
    enabled,
    queryFn: async () => {
      const { data, response } = await api.GET("/api/terms");
      if (!data) throw new ApiError(response);
      return data.data.version;
    },
  });
}
