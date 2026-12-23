import type { QueryClient } from "@tanstack/react-query";
import { replaceDocument } from "@/lib/session";

const channel = typeof window === "undefined" ? undefined : new BroadcastChannel("customer-erasure");

export function announceErasure(ids: string[]) {
  channel?.postMessage(ids);
}

export function onErasure(forget: (ids: string[]) => void) {
  const listener = ({ data }: MessageEvent<string[]>) => forget(data);
  channel?.addEventListener("message", listener);
  return () => channel?.removeEventListener("message", listener);
}

export function forgetContacts(queryClient: QueryClient, ids: string[]) {
  const queryKey = ["customers"];
  const isShown = queryClient
    .getQueryCache()
    .findAll({ queryKey, type: "active" })
    .some(({ queryKey, state }) => {
      const content = JSON.stringify([queryKey, state.data]);
      return ids.some((id) => content.includes(id));
    });
  if (isShown) {
    replaceDocument(window.location.pathname + window.location.search);
    return;
  }
  queryClient.removeQueries({ queryKey, type: "inactive" });
  void queryClient.invalidateQueries({ queryKey });
}
