import { queryOptions, useQuery } from "@tanstack/react-query";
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

// Of every year, the cancelled ones too. Once there is an entry, it is not asked again until something of the finance is saved.
export function useIsBookEmpty(bookId: string) {
  return useQuery({
    queryKey: [...financeKey(bookId), "is-empty"],
    queryFn: async () => {
      const params = { path: { book_id: bookId }, query: { per_page: 1 } };
      return (await answeredBody(api.GET("/api/finance/books/{book_id}/entries", { params }))).meta.total === 0;
    },
    staleTime: ({ state }) => (state.data === false ? Infinity : 0),
  });
}

export function useRentalFeeCounts(enabled: boolean) {
  return useQuery({
    enabled,
    queryKey: financeKey("rental-fee-count"),
    queryFn: async () => {
      const query = { view: "to_review", per_page: 1 } as const;
      return (await answeredBody(api.GET("/api/finance/rental-fees", { params: { query } }))).counts;
    },
  });
}

export function useCommissionCounts(enabled: boolean) {
  return useQuery({
    enabled,
    queryKey: commissionCountKey,
    queryFn: async () => {
      const query = { view: "to_review", per_page: 1 } as const;
      return (await answeredBody(api.GET("/api/finance/commissions", { params: { query } }))).counts;
    },
  });
}
