import type { QueryClient } from "@tanstack/react-query";
import type { components } from "@/lib/api/schema";
import { letBrowserGo } from "@/components/shared/hold-browser";
import { memberIsGone } from "@/components/shared/member-is-gone";
import { showsRecoveryCodes } from "@/components/shared/shows-recovery-codes";
import { openChannel } from "@/lib/open-channel";
import { replaceDocument, type ArrivalNotice } from "@/lib/session";
import { dropLeftBehind } from "@/components/shared/drop-left-behind";
import { textLost } from "@/components/shared/text-loss";

const channel = openChannel("customer-erasure");

export type ErasureNotice = ArrivalNotice;
// "departed": somebody left the agency with customers, and the API does not say which. The id is of nothing shown.
export type Erasure = { id: string; reason: "merged" | "anonymized" | "delivered" | "departed" };
export const departed: Erasure = { id: "", reason: "departed" };
type Forget = (erasure: Erasure, notice?: ErasureNotice, sender?: Element | null) => void;
let forgetInThisTab: Forget = () => {};

export function onErasure(forget: Forget) {
  const listener = ({ data }: MessageEvent<Erasure>) => forget(data);
  const forgetDeparted = () => forget(departed);
  forgetInThisTab = forget;
  channel?.addEventListener("message", listener);
  window.addEventListener(memberIsGone, forgetDeparted);
  return () => {
    forgetInThisTab = () => {};
    channel?.removeEventListener("message", listener);
    window.removeEventListener(memberIsGone, forgetDeparted);
  };
}

export function announceErasure(erasure: Erasure) {
  channel?.postMessage(erasure);
}

// `sender`: something in the sheet that did this, which has nothing to lose.
export function forgetHere(erasure: Erasure, notice?: ErasureNotice, sender?: Element | null) {
  forgetInThisTab(erasure, notice, sender);
}

// The answer of the first try was lost, or somebody else did it: nobody can say which.
export const dealGone = { warning: "Não encontramos este negócio. Ele pode já ter saído da imobiliária." };

// The data cannot stay on the page: the browser must not ask, because staying would keep it.
export function replaceWithoutAsking(path: string, notice: ErasureNotice | undefined, lostText: boolean) {
  letBrowserGo();
  replaceDocument(path, lostText ? sayingTextIsLost(notice) : notice);
}

const mayBeLost = "O que você estava digitando ou enviando pode não ter sido salvo. Confira antes de repetir.";

// It stays until it is closed, whatever the notice was.
function sayingTextIsLost(notice: ErasureNotice | undefined, lost = mayBeLost): ErasureNotice {
  const done = typeof notice === "string" ? notice : notice && ("warning" in notice ? notice.warning : notice.text);
  const codes = document.documentElement.hasAttribute(showsRecoveryCodes)
    ? "Os códigos de recuperação saíram da tela. Se você não os guardou, desative e ative de novo para gerar outros."
    : undefined;
  return { warning: [done, lost, codes].filter(Boolean).join(" ") };
}

export type LostInSheets = "nothing" | "typed" | "sending";

// In the sheets of every page, also of those that Next keeps hidden. One that is closing has nothing to lose, and neither
// does the one that `sender` is in, whose request was done.
export function lostInSheets(sender?: Element | null): LostInSheets {
  const done = sender?.closest("[data-slot=sheet-content]");
  const typed = [...document.querySelectorAll("[data-dirty]")].filter(
    (node) => !node.closest("[data-state=closed]") && !done?.contains(node),
  );
  if (typed.length === 0) return "nothing";
  return typed.some((node) => node.matches("[data-pending], [data-unconfirmed]")) ? "sending" : "typed";
}

// For a new document that takes the sheets of every page away.
export function sayingSheetsAreLost(notice: ErasureNotice | undefined, lost = lostInSheets()) {
  if (lost === "nothing") return notice;
  // Nobody knows whether what was on its way arrived.
  return sayingTextIsLost(notice, lost === "typed" ? textLost : mayBeLost);
}

// The broker who left took customers of a held deal: no page may keep what it read of them. The deal goes along, because
// the API does not say the id of who leaves without being in it. Another tab that shows only that person is not told.
// `path`: where this page goes; without it the person already moved on, and only what was shown decides.
export function forgetDelivered(
  dealId: string,
  { leaving_contact_ids }: components["schemas"]["DealHoldDto"],
  notice: ErasureNotice,
  path?: string,
  sender?: Element | null,
) {
  const ids = [...leaving_contact_ids, dealId];
  for (const id of ids) announceErasure({ id, reason: "delivered" });
  if (path) {
    // What is typed outside a sheet holds the browser.
    const holdsBrowser = !window.dispatchEvent(new Event("beforeunload", { cancelable: true }));
    const lost = lostInSheets(sender);
    letBrowserGo();
    replaceDocument(path, sayingSheetsAreLost(notice, holdsBrowser ? "sending" : lost));
    return;
  }
  for (const id of ids) forgetHere({ id, reason: "delivered" }, id === dealId ? notice : undefined, sender);
}

const uuids = /[\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12}/gi;
// Commissions show the buyer, the history who joined or left a deal, and the record of a departure the customer of each
// deal: by name but without the id. The deals that a captor follows have the short name of the buyer.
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
      // The lists of departures have no customer, and Segurança and Membros read them on every visit.
      const isDeparture = queryKey[1] === "departure-record" && queryKey[3] === "one";
      if (text.includes('"kind":"party_') || text.includes('"kept_property_files":[{') || isDeparture) shown.add(someoneWithoutId);
    }
    const isFollowed = queryKey[0] === "properties" && queryKey.includes("followed-deals");
    if (isFollowed && JSON.stringify(state.data).includes('"customer_name":"')) shown.add(someoneWithoutId);
    if (queryKey[0] === "finance" && queryKey[1] === "commissions") shown.add(someoneWithoutId);
  });
}

export function mustReload(queryClient: QueryClient, shown: Set<string>, { id, reason }: Erasure) {
  // Nobody knows whether this tab shows one of them: it reads again, and what was typed stays.
  if (reason === "departed") return false;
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
    dropLeftBehind(queryClient, queryKey);
    void queryClient.invalidateQueries({ queryKey });
  }
  if (reason !== "merged") void queryClient.resetQueries({ queryKey: commissions });
  if (reason !== "departed") return;
  // Who left is not in the team any more, nor in the list of who may see a book.
  for (const queryKey of [["workspace-people"], ["finance", "members"]]) {
    dropLeftBehind(queryClient, queryKey);
    void queryClient.invalidateQueries({ queryKey });
  }
}
