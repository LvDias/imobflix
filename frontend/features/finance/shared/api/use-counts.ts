import { queryOptions, skipToken, useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api/client";
import { answeredBody } from "./answered";
import { financeKey } from "./use-books";

export const allBooks = "all-books";
export const chargeNoticesKey = financeKey("charge-notices");
export const commissionCountKey = financeKey("commission-count");

const chargeNotices = queryOptions({
  queryKey: chargeNoticesKey,
  queryFn: () => answeredBody(api.GET("/api/finance/charge-notices", { params: { query: { per_page: 5 } } })),
});

export function useChargeNotices() {
  return useQuery(chargeNotices);
}

export function useChargeCount(scope: string | undefined) {
  return useQuery({
    ...chargeNotices,
    select: ({ meta, books }) => (scope === allBooks ? meta.total : books.find(({ book }) => book.id === scope)?.count),
  });
}

export function useCommissionCount() {
  return useQuery<number>({ queryKey: commissionCountKey, queryFn: skipToken });
}
