import { useInfiniteQuery, useQueryClient } from "@tanstack/react-query";
import { thenReread } from "@/components/shared/read-again";
import { api, ApiError } from "@/lib/api/client";
import { joinPages, pages } from "@/lib/api/pages";
import type { components } from "@/lib/api/schema";
import { useCurrentUser } from "@/lib/session";
import { propertiesKey } from "../../shared/api/use-properties";

export type RentalNotice = components["schemas"]["PropertyRentalNoticeDto"];

const noticesKey = [...propertiesKey, "rental-notices"];

export function useRentalNotices() {
  const { data: user } = useCurrentUser();
  return useInfiniteQuery({
    queryKey: noticesKey,
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/properties/rental-notices", {
        params: { query: { page: pageParam, per_page: 5 } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    // One rental may have a notice of each kind.
    select: (loaded) =>
      joinPages({
        pages: loaded.pages.map(({ data, meta }) => ({
          meta,
          data: data.map((row) => ({ ...row, id: `${row.rental_id} ${row.notice.kind}` })),
        })),
      }),
    enabled: Boolean(user?.properties_enabled && user.workspace?.permissions.includes("property:read")),
  });
}

export function useRenewalDismissal() {
  const queryClient = useQueryClient();
  async function send({ property_id: id, rental_id, rental_version: version }: RentalNotice) {
    const { error, response } = await api.POST("/api/properties/{id}/rentals/{rental_id}/renewal-dismissal", {
      params: { path: { id, rental_id }, query: { version } },
    });
    if (!response.ok) throw new ApiError(response, error);
  }
  return (notice: RentalNotice) =>
    thenReread(send(notice), () => queryClient.invalidateQueries({ queryKey: noticesKey }));
}
