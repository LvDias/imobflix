import { useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";
import { rereadOverviewIfRefused } from "@/components/shared/property-overview";
import { answer } from "@/lib/api/answer";
import { api, ApiError } from "@/lib/api/client";
import { pages } from "@/lib/api/pages";
import type { components } from "@/lib/api/schema";
import { useCurrentUser } from "@/lib/session";
import { propertiesKey, propertyKey, useInAgency } from "./use-properties";

export type FollowedDeal = components["schemas"]["FollowedDealDto"];

async function readPage(id: string, page: number, signal: AbortSignal) {
  const { data, error, response } = await api.GET("/api/properties/{id}/followed-deals", {
    params: { path: { id }, query: { page } },
    signal,
  });
  if (!data) throw new ApiError(response, error);
  return data;
}

export function useFollowedDeals(id: string) {
  const queryClient = useQueryClient();
  return useInfiniteQuery({
    queryKey: [...propertyKey(id), "followed-deals"],
    // Refused to who is not the captor any more, which the overview says.
    queryFn: ({ pageParam, signal }) => rereadOverviewIfRefused(queryClient, id, readPage(id, pageParam, signal)),
    ...pages,
    // The API gives these rows no id, on purpose.
    select: (loaded) => loaded.pages.flatMap(({ data }) => data),
  });
}

// The last that moved. Who manages the account sees every deal, and has none here.
export function useMyFollowedDeals() {
  const { data: user } = useCurrentUser();
  const permissions = user?.workspace?.permissions;
  const follows = permissions?.includes("property:read") && !permissions.includes("property:manage");
  const inAgency = useInAgency();
  return useQuery({
    queryKey: [...propertiesKey, "followed-deals"],
    queryFn: ({ signal }) => answer(api.GET("/api/followed-deals", { signal })),
    enabled: Boolean(user?.properties_enabled && inAgency && follows),
  });
}
