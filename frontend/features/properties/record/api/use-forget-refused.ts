import { useQueryClient, type Query } from "@tanstack/react-query";
import { useEffect } from "react";
import type { refusalOf } from "@/components/shared/use-refused-record";
import { isOfProperties } from "../../shared/api/forget-properties";

// The properties of a customer are kept by the id of the customer, and the deals that a captor follows, on Início, by none.
const isListedIn = ({ queryKey, state }: Query, id: string | undefined) =>
  (queryKey[1] === "contact-properties" || queryKey[1] === "followed-deals") &&
  Boolean(id && JSON.stringify(state.data)?.includes(id));

// What was read of a record that the API refuses leaves the memory: of this one when it is gone, and of all of them for
// who may not see properties any more. `recordKey` ends with the id. With `keepsOverview` the
// person still reads what the whole agency does.
export function useForgetRefused(recordKey: string[], refusal: ReturnType<typeof refusalOf>, keepsOverview = false) {
  const queryClient = useQueryClient();
  const address = recordKey.join();
  useEffect(() => {
    if (!refusal) return;
    const queryKey = address.split(",");
    const id = queryKey.at(-1);
    const cache = queryClient.getQueryCache();
    const record = cache.find({ queryKey });
    const overview = cache.find({ queryKey: [...queryKey, "overview"] });
    const refused = cache.findAll({
      predicate: (query) =>
        query !== record &&
        query !== overview &&
        isOfProperties(query.queryKey) &&
        (refusal === "forbidden" || query.queryKey.includes(id) || isListedIn(query, id)),
    });
    // The data goes first: a page left behind keeps what it was showing even out of the cache. The two of the
    // page stay, with only their refusal, or a failure after it would show the last good reading again.
    for (const query of [record, keepsOverview ? undefined : overview, ...refused]) {
      if (query?.state.data !== undefined) query.setState({ data: undefined, dataUpdatedAt: 0 });
    }
    for (const query of refused) cache.remove(query);
  }, [address, keepsOverview, queryClient, refusal]);
}
