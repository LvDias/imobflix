import { onlineManager, type QueryClient, type QueryKey } from "@tanstack/react-query";
import { isUnconfirmed } from "./form-sheet";

// Only after a write: the cache may still have what was there before. What is read to decide something uses `readBefore`.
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

// Before a person decides: ends only with what was read now, and waits for the network. Fails when the reading does.
export async function readBefore<Data>(queryClient: QueryClient, queryKey: QueryKey) {
  return queryClient.getQueryCache().find<Data>({ queryKey })?.fetch(undefined, { cancelRefetch: true });
}

// The same for every list on the screen under a key. A reading that fails is not told: the API refuses what changed.
export async function listsReadBefore(queryClient: QueryClient, queryKey: QueryKey) {
  const shown = queryClient.getQueryCache().findAll({ queryKey, type: "active" }).filter((query) => !query.isDisabled());
  await Promise.allSettled(shown.map((query) => query.fetch(undefined, { cancelRefetch: true })));
}

// After a write. Without an answer the person is told at once, and nobody waits for a reading that may need a network that is
// not there. With one, what it changed on the page comes first: a refusal may take the form away.
export async function rereadAfter(reload: () => Promise<unknown>, error?: unknown) {
  if (error instanceof Error && isUnconfirmed(error)) void reload();
  else await whileOnline(reload());
}

// For a write whose lists are read again also after a failure.
export async function thenReread<Result>(write: Promise<Result>, reload: () => Promise<unknown>) {
  let result: Result;
  try {
    result = await write;
  } catch (error) {
    await rereadAfter(reload, error);
    throw error;
  }
  await rereadAfter(reload);
  return result;
}

// Reads again every list on the screen under a key, or fails: also without network, when React Query ends as if it were done.
export async function readAllAgain(queryClient: QueryClient, queryKey: QueryKey) {
  await whileOnline(queryClient.invalidateQueries({ queryKey }, { throwOnError: true }));
  if (!onlineManager.isOnline()) throw new Error("Nothing new was read.");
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
