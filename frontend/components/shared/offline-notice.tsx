"use client";

import { onlineManager, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { WifiOff } from "lucide-react";
import { useCallback, useSyncExternalStore } from "react";

export function WithoutNetwork({ children }: { children: React.ReactNode }) {
  return (
    <p role="alert" className="flex items-center gap-2 text-sm">
      <WifiOff className="size-4 shrink-0 text-muted-foreground" aria-hidden />
      {children}
    </p>
  );
}

const isWaiting = (client: QueryClient) =>
  !onlineManager.isOnline() && client.getQueryCache().findAll({ type: "active", fetchStatus: "paused" }).length > 0;

// Above any page: something of it, or of the menu, waits for the network, and goes on by itself. A page left behind does not
// count, because it reads nothing while it is hidden.
export function OfflineNotice() {
  const client = useQueryClient();
  const subscribe = useCallback(
    (onChange: () => void) => {
      const stops = [onlineManager.subscribe(onChange), client.getQueryCache().subscribe(onChange)];
      return () => stops.forEach((stop) => stop());
    },
    [client],
  );
  if (!useSyncExternalStore(subscribe, () => isWaiting(client), () => false)) return null;
  return (
    <div className="mb-6">
      <WithoutNetwork>Sem conexão. Os dados são atualizados quando a internet voltar.</WithoutNetwork>
    </div>
  );
}
