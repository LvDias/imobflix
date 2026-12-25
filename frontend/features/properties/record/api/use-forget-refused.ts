import { useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { ApiError } from "@/lib/api/client";
import { propertiesKey, propertyKey } from "../../shared/api/use-properties";

// Without the code of the API it is another question, as the one of new terms, and says nothing about the property.
export function refusalOf(error: unknown) {
  if (!(error instanceof ApiError)) return;
  if (error.status === 404) return "gone";
  if (error.status === 403 && error.detail?.code === "forbidden") return "forbidden";
}

// What was read of a property that the API refuses leaves the memory: of this one when it is gone, and of all of them for
// who may not see properties any more. The owners, the registry number, the files and the authorizations are read by the
// feature of customers, in the families ["customers", "property-…"].
export function useForgetRefused(id: string, refusal: ReturnType<typeof refusalOf>) {
  const queryClient = useQueryClient();
  useEffect(() => {
    if (!refusal) return;
    const cache = queryClient.getQueryCache();
    const record = cache.find({ queryKey: propertyKey(id) });
    const refused = cache.findAll({
      predicate: (query) => {
        const [feature, area] = query.queryKey;
        const isOfProperty =
          feature === propertiesKey[0] || (feature === "customers" && String(area).startsWith("property-"));
        return query !== record && isOfProperty && (refusal === "forbidden" || query.queryKey.includes(id));
      },
    });
    // The data goes first: a page left behind keeps what it was showing even out of the cache. The record stays, with
    // only its refusal, or a failure after it would show the last good reading again.
    for (const query of record ? [record, ...refused] : refused) {
      if (query.state.data !== undefined) query.setState({ data: undefined, dataUpdatedAt: 0 });
    }
    for (const query of refused) cache.remove(query);
  }, [id, queryClient, refusal]);
}
