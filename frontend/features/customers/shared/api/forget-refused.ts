import type { Query, QueryClient, QueryKey } from "@tanstack/react-query";
import { dropLeftBehind } from "@/components/shared/drop-left-behind";
import { dropNoticesWithData } from "@/components/shared/lasting-notice";
import { refusalOf } from "@/components/shared/use-refused-record";

// The properties of an owner are not here: they answer it also when the account has no properties.
// The readings that answer "not found" only when the record is gone, and the reading of that record.
function recordOf([, area, first, second]: QueryKey) {
  if (area === "contact-consents") return ["customers", "contact", first];
  if (area === "checklist") return ["customers", "deal", first];
  if (area === "timeline") return ["customers", first, second];
}

// A record that the API refuses leaves the memory at once, whichever page asked: a page left behind, which is not
// listening, would show it again after a failure.
export function forgetRefused(queryClient: QueryClient) {
  const cache = queryClient.getQueryCache();
  const refused = new WeakSet<Query>();
  return cache.subscribe((event) => {
    if (event.type !== "updated") return;
    if (event.action.type === "success") refused.delete(event.query);
    if (event.action.type !== "error") return;
    const { queryKey } = event.query;
    const { error } = event.action;
    const refusal = refusalOf(error);
    if (queryKey[0] !== "customers" || !refusal) return;
    const isRecord = queryKey[1] === "contact" || queryKey[1] === "deal";
    if (!isRecord && refusal !== "gone") return;
    const recordKey = isRecord ? queryKey : recordOf(queryKey);
    const record = recordKey && cache.find({ queryKey: recordKey });
    if (record && record.state.data !== undefined) {
      // An older question still on its way would answer over the refusal.
      if (record !== event.query) void record.cancel({ silent: true });
      record.setState({ data: undefined, dataUpdatedAt: 0, error, status: "error", fetchStatus: "idle" });
      // One may have what somebody wrote in the record. They do not say of which one they are, so all go.
      dropNoticesWithData();
    }
    if (refusal !== "forbidden" || refused.has(event.query)) return;
    // Once for each refusal, as the page of the record does.
    refused.add(event.query);
    dropLeftBehind(queryClient, ["customers"]);
  });
}
