import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { justRead } from "@/components/shared/just-read";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { api, ApiError } from "@/lib/api/client";
import { joinPages, pages } from "@/lib/api/pages";
import { useCurrentUser } from "@/lib/session";

export const shownAtFirst = 5;

// The registered property or development that the deals came from.
export type DealRecord = { property_id: string; development_id?: never } | { development_id: string; property_id?: never };

async function read(record: DealRecord, page: number, per_page: number, signal: AbortSignal) {
  const query = { ...record, sort: "open_first" as const, page, per_page };
  const { data, error, response } = await api.GET("/api/deals", { params: { query }, signal });
  if (!data) throw new ApiError(response, error);
  return data;
}

const keyOf = (record: DealRecord) =>
  record.property_id
    ? ["customers", "deals", "property", record.property_id]
    : ["customers", "deals", "development", record.development_id];

function useCanRead(record: DealRecord) {
  const { canRead, canReadDevelopments } = usePropertyAccess();
  const { data: user } = useCurrentUser();
  return (record.property_id ? canRead : canReadDevelopments) && Boolean(user?.workspace?.permissions.includes("customer:read"));
}

/** The first ones, and how many there are of each kind. */
export function useRecordDeals(record: DealRecord, isAllowed = true) {
  return useQuery({
    queryKey: [...keyOf(record), "first"],
    queryFn: ({ signal }) => read(record, 1, shownAtFirst, signal),
    select: ({ data, meta, counts }) => ({ deals: data, ...counts, total: meta.total }),
    ...justRead,
    enabled: useCanRead(record) && isAllowed,
  });
}

export function useAllRecordDeals(record: DealRecord, isAsked: boolean) {
  return useInfiniteQuery({
    queryKey: [...keyOf(record), "all"],
    queryFn: ({ pageParam, signal }) => read(record, pageParam, 20, signal),
    ...pages,
    select: joinPages,
    enabled: useCanRead(record) && isAsked,
  });
}
