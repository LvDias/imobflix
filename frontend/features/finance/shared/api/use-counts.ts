import { skipToken, useQuery } from "@tanstack/react-query";
import { financeKey } from "./use-books";

export const allBooks = "all-books";
export const chargeCountKey = (scope: string) => [...financeKey(scope), "charge-count"];
export const commissionCountKey = financeKey("commission-count");

export function useChargeCount(scope: string) {
  return useQuery<number>({ queryKey: chargeCountKey(scope), queryFn: skipToken });
}

export function useCommissionCount() {
  return useQuery<number>({ queryKey: commissionCountKey, queryFn: skipToken });
}
