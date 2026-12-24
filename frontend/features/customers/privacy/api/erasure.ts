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

const uuids = /[\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12}/gi;
// Commissions show the buyer, and the history who joined or left a deal, by name but without the id.
// So may the name of a file that stays with a property.
const someoneWithoutId = "someone";

// Next keeps earlier pages hidden in the document, also after their data left the cache or was read again without the
// person. So the tab remembers whom it has shown: only ids, never a name.
export function rememberShown(queryClient: QueryClient, shown: Set<string>) {
  return queryClient.getQueryCache().subscribe((event) => {
    if (event.type !== "updated" || event.action.type !== "success") return;
    const { queryKey, state } = event.query;
    if (queryKey[0] === "customers") {
      const text = JSON.stringify([queryKey, state.data]);
      for (const id of text.match(uuids) ?? []) shown.add(id);
      if (text.includes('"kind":"party_') || text.includes('"kept_property_files":[{')) shown.add(someoneWithoutId);
    }
    if (queryKey[0] === "finance" && queryKey[1] === "commissions") shown.add(someoneWithoutId);
  });
}

export function mustReload(queryClient: QueryClient, shown: Set<string>, { id, reason }: Erasure) {
  if (reason === "merged") return window.location.pathname === `/clientes/${id}`;
  if (shown.has(id) || shown.has(someoneWithoutId)) return true;
  // A page that is still reading the person.
  return queryClient
    .getQueryCache()
    .findAll({ queryKey: ["customers"], type: "active" })
    .some(({ queryKey, state }) => JSON.stringify([queryKey, state.data]).includes(id));
}

export function dropPersonalData(queryClient: QueryClient, reason: Erasure["reason"]) {
  const commissions = ["finance", "commissions"];
  for (const queryKey of [["customers"], ["properties"], commissions]) {
    queryClient.removeQueries({ queryKey, type: "inactive" });
    void queryClient.invalidateQueries({ queryKey });
  }
  if (reason === "anonymized") void queryClient.resetQueries({ queryKey: commissions });
}
