import type { QueryClient, QueryKey } from "@tanstack/react-query";

// Reads one query again and gives what came, or fails. Without network React Query leaves a reading for later: the promise
// ends as if it were done, or waits with it, and the cache still has what was there before.
export async function readAgain<Data>(queryClient: QueryClient, queryKey: QueryKey) {
  const cache = queryClient.getQueryCache();
  const find = () => cache.find<Data>({ queryKey });
  const before = find()?.state.dataUpdateCount;
  let stop = () => {};
  // Also when the network goes away between two tries.
  const paused = new Promise<never>((_, reject) => {
    stop = cache.subscribe(({ query }) => {
      if (query === find() && query.state.fetchStatus === "paused") reject(new Error("The reading waits for the network."));
    });
  });
  try {
    await Promise.race([queryClient.refetchQueries({ queryKey, exact: true }, { throwOnError: true }), paused]);
  } finally {
    stop();
  }
  const read = find();
  if (!read || read.state.dataUpdateCount === before) throw new Error("Nothing new was read.");
  return read.state.data;
}
