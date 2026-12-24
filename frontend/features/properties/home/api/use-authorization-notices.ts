import { useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { propertiesKey } from "../../shared/api/use-properties";

export function useAuthorizationNotices() {
  const { data: user } = useCurrentUser();
  return useQuery({
    queryKey: [...propertiesKey, "authorization-notices"],
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/properties/authorization-notices", {
        params: { query: { page: 1, per_page: 5 } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    enabled: Boolean(user?.properties_enabled && user.workspace?.permissions.includes("property:read")),
  });
}
