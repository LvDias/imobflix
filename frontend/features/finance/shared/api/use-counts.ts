import { skipToken, useQuery } from "@tanstack/react-query";
import { financeKey } from "./use-books";

export const allBooks = "all-books";
export const chargeCountKey = (scope: string | undefined) => [...financeKey("charge-count"), scope];
export const commissionCountKey = financeKey("commission-count");

export function useChargeCount(scope: string | undefined) {
  return useQuery<number>({ queryKey: chargeCountKey(scope), queryFn: skipToken });
}

export function useCommissionCount() {
  return useQuery<number>({ queryKey: commissionCountKey, queryFn: skipToken });
}
