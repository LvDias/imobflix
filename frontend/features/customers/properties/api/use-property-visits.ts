import { useInfiniteQuery } from "@tanstack/react-query";
import { joinPages, pages } from "@/features/customers/shared/api/pages";
import { api, ApiError } from "@/lib/api/client";

export function usePropertyVisits(id: string, state: "scheduled" | "happened") {
  return useInfiniteQuery({
    queryKey: ["customers", "property-visits", id, state],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/properties/{id}/visits", {
        params: { path: { id }, query: { state, page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: (read) => ({ ...joinPages(read), customers: read.pages.at(-1)?.customers ?? 0 }),
  });
}
