import { onlineManager, type UseQueryResult } from "@tanstack/react-query";
import { WifiOff } from "lucide-react";
import { useSyncExternalStore } from "react";
import { LoadFailure } from "./load-failure";

export function useIsWaitingForNetwork(isPaused: boolean) {
  const isOnline = useSyncExternalStore(onlineManager.subscribe, () => onlineManager.isOnline(), () => true);
  return isPaused && !isOnline;
}

export function WithoutNetwork({ children }: { children: React.ReactNode }) {
  return (
    <p role="alert" className="flex items-center gap-2 text-sm">
      <WifiOff className="size-4 shrink-0 text-muted-foreground" aria-hidden />
      {children}
    </p>
  );
}

// Above a record that was read before and could not be read again. Without network the reading waits and goes on by itself,
// so there is nothing to press. With network, it waits only after a failure.
export function RefreshNotice({
  query: { isPaused, isRefetchError, isFetching },
  onRetry,
}: {
  query: Pick<UseQueryResult, "isPaused" | "isRefetchError" | "isFetching">;
  onRetry: () => void;
}) {
  const isWaiting = useIsWaitingForNetwork(isPaused);
  if (isWaiting) return <WithoutNetwork>Sem conexão. Os dados são atualizados quando a internet voltar.</WithoutNetwork>;
  if (!isRefetchError && !isPaused) return null;
  return (
    <LoadFailure retrying={isFetching} onRetry={onRetry}>
      Não foi possível atualizar.
    </LoadFailure>
  );
}
