import { useQueryClient, type Query } from "@tanstack/react-query";
import { useEffect } from "react";
import { dropNoticesWithData } from "@/components/shared/lasting-notice";
import type { refusalOf } from "@/components/shared/use-refused-record";
import { isOfProperties } from "../../shared/api/forget-properties";

// Lists that have the property inside, and not in their address.
const lists = ["contact-properties", "contact-rentals", "referred-properties", "matching-properties", "followed-deals", "owner-notices"];
const isListedIn = ({ queryKey, state }: Query, id: string | undefined) =>
  lists.includes(String(queryKey[1])) && Boolean(id && JSON.stringify(state.data)?.includes(id));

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
    // One may have the name of an owner or of a file. They do not say of which record they are, so all go.
    // What only the overview shows was never lost.
    const lost = [record, keepsOverview ? undefined : overview];
    if (lost.some((query) => query?.state.data !== undefined)) dropNoticesWithData();
    // The data goes first: a page left behind keeps what it was showing even out of the cache. The two of the
    // page stay, with only their refusal, or a failure after it would show the last good reading again.
    for (const query of [...lost, ...refused]) {
      if (query?.state.data !== undefined) query.setState({ data: undefined, dataUpdatedAt: 0 });
    }
    for (const query of refused) cache.remove(query);
  }, [address, keepsOverview, queryClient, refusal]);
}
