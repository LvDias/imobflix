import { onlineManager, type QueryClient, type QueryKey } from "@tanstack/react-query";

// Waits for a reading, but not for the network when that goes away meanwhile, also between two tries. The reading goes on
// when it is back.
export async function whileOnline(reading: Promise<unknown>) {
  let stop = () => {};
  const offline = new Promise<void>((resolve) => {
    if (!onlineManager.isOnline()) resolve();
    stop = onlineManager.subscribe((isOnline) => {
      if (!isOnline) resolve();
    });
  });
  try {
    await Promise.race([reading, offline]);
  } finally {
    stop();
  }
}

// Reads one query again and gives what came, or fails. Without network React Query leaves a reading for later: the promise
// ends as if it were done, or waits with it, and the cache still has what was there before.
export async function readAgain<Data>(queryClient: QueryClient, queryKey: QueryKey) {
  const find = () => queryClient.getQueryCache().find<Data>({ queryKey });
  const before = find()?.state.dataUpdateCount;
  await whileOnline(queryClient.refetchQueries({ queryKey, exact: true }, { throwOnError: true }));
  const read = find();
  if (!read || read.state.dataUpdateCount === before) throw new Error("Nothing new was read.");
  return read.state.data;
}
