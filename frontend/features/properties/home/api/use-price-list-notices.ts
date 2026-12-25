import { useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { developmentsKey } from "../../developments/api/use-developments";

export function usePriceListNotices() {
  const { data: user } = useCurrentUser();
  return useQuery({
    queryKey: [...developmentsKey, "price-list-notices"],
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/developments/price-list-notices", {
        params: { query: { page: 1, per_page: 5 } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    enabled: Boolean(user?.developments_enabled && user.workspace?.permissions.includes("property:read")),
  });
}
