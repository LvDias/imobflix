import type { Query, QueryClient, QueryKey } from "@tanstack/react-query";

// Drops what the pages left behind read. A list that shows the earlier answer while the next one arrives keeps the
// reading even out of the cache, so its data goes first.
export function dropLeftBehind(queryClient: QueryClient, queryKey: QueryKey, predicate?: (query: Query) => boolean) {
  const leftBehind = { queryKey, type: "inactive", predicate } as const;
  for (const query of queryClient.getQueryCache().findAll(leftBehind)) {
    if (query.state.data !== undefined) query.setState({ data: undefined, dataUpdatedAt: 0 });
  }
  queryClient.removeQueries(leftBehind);
}
