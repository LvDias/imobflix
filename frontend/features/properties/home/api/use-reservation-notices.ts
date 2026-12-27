import { useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { unitsKey } from "../../developments/api/use-units";

export function useReservationNotices() {
  const { data: user } = useCurrentUser();
  return useQuery({
    queryKey: [...unitsKey, "notices"],
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/developments/reservation-notices", {
        params: { query: { page: 1, per_page: 5 } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    enabled: Boolean(user?.development_units_enabled && user.workspace?.permissions.includes("property:read")),
  });
}
