import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { answer } from "@/features/customers/shared/api/answer";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import type { MonthRental, RentalFilter } from "../schemas/month";
import { toSummary } from "./month-answers";
import { useHasRentalMonths } from "./use-rental-months";
import { rentalsKey } from "./use-rentals";

// What is recorded in a month changes these too, so they are under the key of the rentals.
const dueKey = [...rentalsKey, "due"];
export const rentalsPerPage = 20;

const toRentals = ({ data, meta }: components["schemas"]["AccountRentalMonthListResponse"]) => ({
  rows: data.map(
    ({ code, month, property_id, rental_id, title }): MonthRental => ({
      propertyId: property_id,
      title,
      code,
      month: toSummary(rental_id, month),
    }),
  ),
  total: meta.total,
});

const filters = {
  all: "all",
  late: "late",
  toTransfer: "to_transfer",
  feeToReceive: "fee_to_receive",
  toCheck: "to_check",
} as const;

export function useDueRentals(due_month: string, filter: RentalFilter, page: number) {
  return useQuery({
    // The other filters are of every month.
    queryKey: [...dueKey, "list", filter, filter === "all" ? due_month : null, page],
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/properties/rental-months", {
        params: { query: { due_month, filter: filters[filter], page, per_page: rentalsPerPage } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return toRentals(data);
    },
  });
}

// While another month loads, only what is of every month still holds.
export function useRentalSums(due_month: string) {
  return useQuery({
    queryKey: [...dueKey, "sums", due_month],
    queryFn: async ({ signal }) => {
      const sums = await answer(api.GET("/api/properties/rental-months/summary", { params: { query: { due_month } }, signal }));
      return {
        last: sums.last_due_month,
        counts: {
          all: sums.counts.all,
          late: sums.counts.late,
          toTransfer: sums.counts.to_transfer,
          feeToReceive: sums.counts.fee_to_receive,
          toCheck: sums.counts.to_check,
        },
        sums: {
          toReceive: sums.to_receive_cents,
          late: sums.late_cents,
          ofOwners: sums.to_transfer_cents,
          feeToReceive: sums.fee_to_receive_cents,
          advanced: sums.advanced_cents,
          paidInExcess: sums.excess_cents,
        },
      };
    },
    placeholderData: keepPreviousData,
  });
}

export function useMonthNotices(kind: "late" | "transfer") {
  const canSeeDocuments = useCanSeeDocuments();
  const hasMonths = useHasRentalMonths();
  return useQuery({
    queryKey: [...dueKey, "notices", kind],
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/properties/rental-month-notices", {
        params: { query: { kind, per_page: 5 } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return toRentals(data);
    },
    enabled: hasMonths && canSeeDocuments,
  });
}
