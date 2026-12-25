import type { QueryClient, QueryKey } from "@tanstack/react-query";
import { dropLeftBehind } from "@/components/shared/drop-left-behind";
import { refusalOf } from "@/components/shared/use-refused-record";
import { propertiesKey } from "./use-properties";

// The feature of customers reads some of it too: the owners, the registry number, the files and the authorizations, in the
// families ["customers", "property-…"], and the owners again in a deal, by the id of the property; and the properties of a
// customer, by the id of the customer.
export const isOfProperties = ([feature, area]: QueryKey) =>
  feature === propertiesKey[0] ||
  (feature === "customers" && /^(property-.*|linked-owners|contact-properties)$/.test(String(area)));

export function dropPropertiesLeftBehind(queryClient: QueryClient) {
  dropLeftBehind(queryClient, propertiesKey);
  dropLeftBehind(queryClient, ["customers"], ({ queryKey }) => isOfProperties(queryKey));
}

// Any reading of properties that the API forbids: the pages left behind are not listening, and lose all of them. The page of
// a property does the rest for the one on the screen.
export function forgetForbidden(queryClient: QueryClient) {
  return queryClient.getQueryCache().subscribe((event) => {
    if (event.type !== "updated" || event.action.type !== "error" || !isOfProperties(event.query.queryKey)) return;
    if (refusalOf(event.action.error) === "forbidden") dropPropertiesLeftBehind(queryClient);
  });
}
