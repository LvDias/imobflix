import { useEffect, useEffectEvent, useLayoutEffect, useRef } from "react";
import { toast } from "sonner";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { lossOf, textLost } from "@/components/shared/text-loss";
import { shownElement } from "@/components/shared/shown-element";
import type { components } from "@/lib/api/schema";

type Deal = Pick<components["schemas"]["DealDto"], "id" | "parties" | "description">;
type Party = Deal["parties"][number];

// What the API answers as the name of who was anonymized.
const anonymized = "Pessoa removida";
const changedHere = new Map<string, number>();

// The participants were changed from this tab: the next reading brings nothing that the person did not do.
export function rememberOwnParticipants(dealId: string) {
  changedHere.set(dealId, Date.now());
}

export const changedHereSince = (dealId: string, at: number) => (changedHere.get(dealId) ?? 0) > at;

export const isAnonymized = ({ name }: { name: string }) => name === anonymized;
// The number of who can still be written to and called from the deal.
export const reachablePhone = (party: Party) => (party.left_on || isAnonymized(party) ? undefined : (party.whatsapp ?? undefined));
const isThere = (party: Party) => !isAnonymized(party) && !party.left_on;

function hasLost(before: Party[], now: Party[]) {
  const there = new Set(now.filter(isThere).map(({ contact_id }) => contact_id));
  return !before.filter(isThere).every(({ contact_id }) => there.has(contact_id));
}

const isTyped = (footer: Element) => footer.matches("[data-dirty]:not([data-pending])");
const lossIn = (footer: Element) => (isTyped(footer) ? lossOf([footer]) : undefined);
const openFooter = (page: string | undefined) =>
  shownElement(`[data-slot=form-sheet-footer]${page ? `[data-page="${page}"]` : ":not([data-page])"}`) ?? undefined;

// The open sheet of the page, or of one without a record, such as the board. A sheet that is sending says by itself what
// came of it, so its text does not count as lost.
export function openSheet(page: string | undefined) {
  const footer = openFooter(page);
  return footer && { loss: lossIn(footer) };
}

// What came of a sending is the only thing to say when it works. When it does not, `act` comes after it, and not at all if
// the sheet is gone. `typed`: the sheet, for who has to say what was lost out of it too.
export function afterSending(page: string | undefined, act: (loss?: string, typed?: Element) => void) {
  const footer = openFooter(page);
  const decide = () => (footer && isTyped(footer) ? act(lossOf([footer]), footer) : act());
  if (!footer?.matches("[data-pending]")) return decide();
  const observer = new MutationObserver(() => {
    if (footer.matches("[data-pending]")) return;
    observer.disconnect();
    if (footer.isConnected && !footer.closest("[data-state=closed]")) decide();
  });
  observer.observe(footer, { attributeFilter: ["data-pending"] });
}

export function sayParticipantChanged(dealId: string, loss?: string) {
  const notice = ["Um participante deste negócio mudou.", loss, (!loss || loss === textLost) && "Confira antes de continuar."];
  toast.warning(notice.filter(Boolean).join(" "), { ...lastingNotice, id: `participants-${dealId}` });
}

// One notice for each deal: the list and the sheet may both find out.
export function sayDealGone(dealId: string, loss?: string) {
  const notice = ["Este negócio não está mais disponível.", loss];
  toast.warning(notice.filter(Boolean).join(" "), { ...lastingNotice, id: `gone-${dealId}` });
}

// The sheets of a deal keep what they read when they opened. `onLost` runs when the page comes back and its first reading
// says that a participant left or was anonymized.
export function useLostParticipants(
  deal: Deal | undefined,
  readAt: number,
  onLost: (change: { isDescriptionErased: boolean }) => void,
) {
  const left = useRef<{ deal: Deal; at: number }>(undefined);

  const leave = useEffectEvent(() => {
    // Hidden again before any reading: what counts is still what was there the first time.
    if (deal) left.current ??= { deal, at: Date.now() };
  });
  useLayoutEffect(() => () => leave(), []);

  const compare = useEffectEvent(() => {
    const before = left.current;
    if (!before || !deal || readAt <= before.at) return;
    left.current = undefined;
    if (changedHereSince(deal.id, before.at) || !hasLost(before.deal.parties, deal.parties)) return;
    onLost({ isDescriptionErased: Boolean(before.deal.description) && !deal.description });
  });
  useEffect(() => compare(), [deal, readAt]);
}
