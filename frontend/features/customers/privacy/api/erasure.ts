import type { QueryClient } from "@tanstack/react-query";

const channel = typeof window === "undefined" ? undefined : new BroadcastChannel("customer-erasure");

export type ErasureNotice = string | { warning: string };
type Forget = (ids: string[], notice?: ErasureNotice) => void;
let forgetInThisTab: Forget = () => {};

export function onErasure(forget: Forget) {
  const listener = ({ data }: MessageEvent<string[]>) => forget(data);
  forgetInThisTab = forget;
  channel?.addEventListener("message", listener);
  return () => {
    forgetInThisTab = () => {};
    channel?.removeEventListener("message", listener);
  };
}

export function announceErasure(ids: string[]) {
  channel?.postMessage(ids);
}

export function forgetHere(ids: string[], notice: ErasureNotice) {
  forgetInThisTab(ids, notice);
}

export function isShowing(queryClient: QueryClient, ids: string[]) {
  return queryClient
    .getQueryCache()
    .findAll({ queryKey: ["customers"], type: "active" })
    .some(({ queryKey, state }) => {
      const content = JSON.stringify([queryKey, state.data]);
      return ids.some((id) => content.includes(id));
    });
}

export function dropPersonalData(queryClient: QueryClient) {
  queryClient.removeQueries({ queryKey: ["customers"], type: "inactive" });
  void queryClient.invalidateQueries({ queryKey: ["customers"] });
  void queryClient.resetQueries({ queryKey: ["finance", "commissions"] });
}
