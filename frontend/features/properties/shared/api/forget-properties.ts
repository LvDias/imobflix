import type { QueryClient, QueryKey } from "@tanstack/react-query";
import { dropLeftBehind } from "@/components/shared/drop-left-behind";
import { propertiesKey } from "./use-properties";

// The feature of customers reads some of it too: the owners, the registry number, the files and the authorizations, in the
// families ["customers", "property-…"], and the owners again in a deal, by the id of the property; and the properties and the
// rentals of a customer, what they referred and what fits their search, by the id of the customer. The notices to a captor have
// the code and the title.
export const isOfProperties = ([feature, area]: QueryKey) =>
  feature === propertiesKey[0] ||
  (feature === "customers" &&
    /^(property-.*|linked-owners|contact-properties|contact-rentals|referred-properties|matching-.*|owner-notices)$/.test(String(area)));

// What is in the families of customers is read again with them.
export const readPropertiesAgain = (queryClient: QueryClient) =>
  void queryClient.invalidateQueries({ queryKey: propertiesKey });

export function dropPropertiesLeftBehind(queryClient: QueryClient) {
  dropLeftBehind(queryClient, propertiesKey);
  dropLeftBehind(queryClient, ["customers"], ({ queryKey }) => isOfProperties(queryKey));
}
