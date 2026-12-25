import type { QueryClient, QueryKey } from "@tanstack/react-query";
import { dropLeftBehind } from "@/components/shared/drop-left-behind";

// The commissions show the buyer of each deal.
const areas = [["customers"], ["finance", "commissions"]];

// The readings whose refusal takes the others along. The record of a customer and of a deal have forgetRefused, once for each
// refusal, and what is of a property has the watch of the properties.
export const isOfCustomers = ([feature, area]: QueryKey) =>
  feature === "customers" && area !== "contact" && area !== "deal" && !String(area).startsWith("property-");

export function dropCustomersLeftBehind(queryClient: QueryClient) {
  for (const queryKey of areas) dropLeftBehind(queryClient, queryKey);
}

export function readCustomersAgain(queryClient: QueryClient) {
  for (const queryKey of areas) void queryClient.invalidateQueries({ queryKey });
}
