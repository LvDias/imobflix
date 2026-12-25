import { useQueryClient, type QueryKey } from "@tanstack/react-query";
import { useEffect } from "react";
import { ApiError } from "@/lib/api/client";
import { propertiesKey } from "../../shared/api/use-properties";

// Without the code of the API it is another question, as the one of new terms, and says nothing about the property.
export function refusalOf(error: unknown) {
  if (!(error instanceof ApiError)) return;
  if (error.status === 404 && error.detail?.code === "not_found") return "gone";
  if (error.status === 403 && error.detail?.code === "forbidden") return "forbidden";
}

// The feature of customers reads some of it too: the owners, the registry number, the files and the authorizations, in the
// families ["customers", "property-…"], and the owners again in a deal, by the id of the property; and the properties of a
// customer, by the id of the customer.
const isOfProperties = ([feature, area]: QueryKey) =>
  feature === propertiesKey[0] ||
  (feature === "customers" && /^(property-.*|linked-owners|contact-properties)$/.test(String(area)));

// What was read of a record that the API refuses leaves the memory: of this one when it is gone, and of all of them for
// who may not see properties any more. `recordKey` ends with the id.
export function useForgetRefused(recordKey: string[], refusal: ReturnType<typeof refusalOf>) {
  const queryClient = useQueryClient();
  const address = recordKey.join();
  useEffect(() => {
    if (!refusal) return;
    const queryKey = address.split(",");
    const id = queryKey.at(-1);
    const cache = queryClient.getQueryCache();
    const record = cache.find({ queryKey });
    const refused = cache.findAll({
      predicate: (query) =>
        query !== record &&
        isOfProperties(query.queryKey) &&
        (refusal === "forbidden" || query.queryKey.includes(id)),
    });
    // The data goes first: a page left behind keeps what it was showing even out of the cache. The record stays, with
    // only its refusal, or a failure after it would show the last good reading again.
    for (const query of record ? [record, ...refused] : refused) {
      if (query.state.data !== undefined) query.setState({ data: undefined, dataUpdatedAt: 0 });
    }
    for (const query of refused) cache.remove(query);
  }, [address, queryClient, refusal]);
}
