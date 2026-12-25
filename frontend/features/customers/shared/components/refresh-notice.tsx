import { onlineManager, type UseQueryResult } from "@tanstack/react-query";
import { useSyncExternalStore } from "react";
import { LoadFailure } from "./load-failure";

export function useIsWaitingForNetwork(isPaused: boolean) {
  const isOnline = useSyncExternalStore(onlineManager.subscribe, () => onlineManager.isOnline(), () => true);
  return isPaused && !isOnline;
}

// Above a record that was read before and could not be read again. Without network the reading goes on by itself, and
// OfflineNotice says it, above the page. With network, it waits only after a failure.
export function RefreshNotice({
  query: { isPaused, isRefetchError, isFetching },
  onRetry,
}: {
  query: Pick<UseQueryResult, "isPaused" | "isRefetchError" | "isFetching">;
  onRetry: () => void;
}) {
  const isWaiting = useIsWaitingForNetwork(isPaused);
  if (isWaiting || (!isRefetchError && !isPaused)) return null;
  return (
    <LoadFailure retrying={isFetching} onRetry={onRetry}>
      Não foi possível atualizar.
    </LoadFailure>
  );
}
