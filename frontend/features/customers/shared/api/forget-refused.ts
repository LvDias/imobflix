import type { QueryClient, QueryKey } from "@tanstack/react-query";
import { refusalOf } from "./use-refused-record";

// The readings under the address of one customer: the API answers "not found" to all of them when it does so to the record.
function customerOf([, area, first, second]: QueryKey) {
  if (area === "contact" || area === "contact-consents" || area === "contact-properties") return first;
  if (area === "timeline" && first === "contact") return second;
}

// A record that the API refuses leaves the memory at once, whichever page asked: a page left behind, which is not
// listening, would show it again after a failure.
export function forgetRefused(queryClient: QueryClient) {
  const cache = queryClient.getQueryCache();
  return cache.subscribe((event) => {
    if (event.type !== "updated" || event.action.type !== "error") return;
    const { queryKey } = event.query;
    const { error } = event.action;
    const refusal = refusalOf(error);
    if (queryKey[0] !== "customers" || !refusal) return;
    const isRecord = queryKey[1] === "contact" || queryKey[1] === "deal";
    if (!isRecord && refusal !== "gone") return;
    const customer = customerOf(queryKey);
    if (!isRecord && !customer) return;
    const record = isRecord ? event.query : cache.find({ queryKey: ["customers", "contact", customer] });
    if (!record || record.state.data === undefined) return;
    record.setState({ data: undefined, dataUpdatedAt: 0, error, status: "error" });
  });
}
