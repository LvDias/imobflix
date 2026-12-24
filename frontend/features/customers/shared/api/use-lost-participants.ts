import { useEffect, useEffectEvent, useLayoutEffect, useRef } from "react";
import { toast } from "sonner";
import { lastingNotice } from "@/components/shared/lasting-notice";
import type { components } from "@/lib/api/schema";

type Deal = Pick<components["schemas"]["DealDto"], "id" | "parties">;

// What the API answers as the name of who was anonymized.
const anonymized = "Pessoa removida";
const changedHere = new Map<string, number>();

// The participants were changed from this tab: the next reading brings nothing that the person did not do.
export function rememberOwnParticipants(dealId: string) {
  changedHere.set(dealId, Date.now());
}

const isThere = ({ name, left_on }: Deal["parties"][number]) => name !== anonymized && !left_on;

// The sheets of a deal keep what they read when they opened. When the page comes back and the first reading says that a
// participant left or was anonymized, `closeSheets` takes them away, with what was typed. It answers whether one was open.
export function useLostParticipants(deal: Deal | undefined, readAt: number, closeSheets: () => boolean) {
  const left = useRef<{ parties: Deal["parties"]; at: number }>(undefined);

  const leave = useEffectEvent(() => {
    // Hidden again before any reading: what counts is still what was there the first time.
    if (deal) left.current ??= { parties: deal.parties, at: Date.now() };
  });
  useLayoutEffect(() => () => leave(), []);

  const compare = useEffectEvent(() => {
    const before = left.current;
    if (!before || !deal || readAt <= before.at) return;
    left.current = undefined;
    if ((changedHere.get(deal.id) ?? 0) > before.at) return;
    const there = new Set(deal.parties.filter(isThere).map(({ contact_id }) => contact_id));
    if (before.parties.filter(isThere).every(({ contact_id }) => there.has(contact_id))) return;
    if (!closeSheets()) return;
    toast.warning("Um participante deste negócio mudou. Confira antes de continuar.", { ...lastingNotice, id: `participants-${deal.id}` });
  });
  useEffect(() => compare(), [deal, readAt]);
}
