import { useQuery } from "@tanstack/react-query";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { api, ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import type { DealCard } from "./use-deals";

const perPage = 100;

// The registered property or development that the deals came from.
type DealRecord = { property_id: string; development_id?: never } | { development_id: string; property_id?: never };

async function readAll(record: DealRecord, signal: AbortSignal) {
  const deals: DealCard[] = [];
  for (let page = 1; ; page++) {
    const query = { ...record, page, per_page: perPage };
    const { data, error, response } = await api.GET("/api/deals", { params: { query }, signal });
    if (!data) throw new ApiError(response, error);
    deals.push(...data.data);
    if (data.data.length < perPage || deals.length >= data.meta.total) return deals;
  }
}

const isOpen = ({ closed_on, loss_reason }: DealCard) => !closed_on && !loss_reason;

// Every one of them, because the page counts the open and the closed ones.
export function useRecordDeals(record: DealRecord) {
  const { canRead, canReadDevelopments } = usePropertyAccess();
  const { data: user } = useCurrentUser();
  return useQuery({
    queryKey: record.property_id
      ? ["customers", "deals", "property", record.property_id]
      : ["customers", "deals", "development", record.development_id],
    queryFn: ({ signal }) => readAll(record, signal),
    select: (deals) => ({
      deals: [...deals.filter(isOpen), ...deals.filter((deal) => !isOpen(deal))],
      open: deals.filter(isOpen).length,
      closed: deals.filter(({ closed_on }) => closed_on).length,
      total: deals.length,
    }),
    enabled: (record.property_id ? canRead : canReadDevelopments) && Boolean(user?.workspace?.permissions.includes("customer:read")),
  });
}
