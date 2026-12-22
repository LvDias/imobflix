import { useInfiniteQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import { followUpsKey } from "./follow-ups-key";
import { joinPages, pages } from "./pages";

export function useOpenFollowUps(place: { contact_id: string } | { deal_id: string }) {
  return useInfiniteQuery({
    queryKey: [...followUpsKey, place],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/follow-ups", {
        params: { query: { ...place, page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: joinPages,
  });
}
