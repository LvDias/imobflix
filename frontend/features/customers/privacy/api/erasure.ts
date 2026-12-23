import type { QueryClient } from "@tanstack/react-query";

const channel = typeof window === "undefined" ? undefined : new BroadcastChannel("customer-erasure");

export type ErasureNotice = string | { warning: string };
export type Erasure = { id: string; reason: "merged" | "anonymized" };
type Forget = (erasure: Erasure, notice?: ErasureNotice) => void;
let forgetInThisTab: Forget = () => {};

export function onErasure(forget: Forget) {
  const listener = ({ data }: MessageEvent<Erasure>) => forget(data);
  forgetInThisTab = forget;
  channel?.addEventListener("message", listener);
  return () => {
    forgetInThisTab = () => {};
    channel?.removeEventListener("message", listener);
  };
}

export function announceErasure(erasure: Erasure) {
  channel?.postMessage(erasure);
}

export function forgetHere(erasure: Erasure, notice: ErasureNotice) {
  forgetInThisTab(erasure, notice);
}

export function mustReload(queryClient: QueryClient, { id, reason }: Erasure) {
  if (reason === "merged") return window.location.pathname === `/clientes/${id}`;
  return queryClient
    .getQueryCache()
    .findAll({ queryKey: ["customers"], type: "active" })
    .some(({ queryKey, state }) => JSON.stringify([queryKey, state.data]).includes(id));
}

export function dropPersonalData(queryClient: QueryClient, reason: Erasure["reason"]) {
  const commissions = ["finance", "commissions"];
  for (const queryKey of [["customers"], commissions]) {
    queryClient.removeQueries({ queryKey, type: "inactive" });
    void queryClient.invalidateQueries({ queryKey });
  }
  if (reason === "anonymized") void queryClient.resetQueries({ queryKey: commissions });
}
