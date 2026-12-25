import type { QueryClient, QueryKey } from "@tanstack/react-query";
import { dropLeftBehind } from "@/components/shared/drop-left-behind";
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
