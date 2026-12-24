import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useEffectEvent, useLayoutEffect, useRef } from "react";
import { toast } from "sonner";
import { lastingNotice } from "@/components/shared/lasting-notice";
import {
  changedHereSince,
  isAnonymized,
  openSheet,
  sayParticipantChanged,
} from "@/features/customers/shared/api/use-lost-participants";
import { refusalOf } from "@/features/customers/shared/api/use-refused-record";
import { readDeal, type Column, type DealCard } from "./use-deals";

type Customer = Pick<DealCard["customer"], "contact_id" | "name">;

function cardIn(data: unknown, id: string) {
  const cards = Array.isArray(data)
    ? (data as Column[]).flatMap(({ deals }) => deals)
    : ((data as { data?: DealCard[] } | undefined)?.data ?? []);
  return cards.find((card) => card.id === id);
}

// The sheets that open from a card keep what it said. When the page comes back, its first reading tells whether the deal is
// still of the same customer; if not, `close` takes the sheet away.
export function useChangedCustomer(card: DealCard | undefined, close: () => void) {
  const queryClient = useQueryClient();
  const left = useRef<{ card: DealCard; at: number }>(undefined);

  const leave = useEffectEvent(() => {
    if (left.current?.card !== card) left.current = undefined;
    if (card) left.current ??= { card, at: Date.now() };
  });

  // Opened again, the sheet has another card.
  const isStillOpen = useEffectEvent((before: DealCard) => card === before);
  const end = useEffectEvent((say: (isTextLost: boolean) => void) => {
    const isTextLost = openSheet(undefined)?.isTyped ?? false;
    close();
    say(isTextLost);
  });

  const compare = useEffectEvent(({ card: before, at }: { card: DealCard; at: number }, now: Customer | undefined) => {
    if (!now || !isStillOpen(before) || changedHereSince(before.id, at)) return;
    const wasAnonymized = isAnonymized(now) && !isAnonymized(before.customer);
    if (now.contact_id === before.customer.contact_id && !wasAnonymized) return;
    end((isTextLost) => sayParticipantChanged(before.id, isTextLost));
  });

  const check = useEffectEvent(async (data: unknown) => {
    const before = left.current;
    if (!before) return;
    // Until something is known of the customer, each reading is compared; whichever tells it first decides.
    const decide = () => {
      if (left.current !== before) return false;
      left.current = undefined;
      return true;
    };
    const { id } = before.card;
    const found = cardIn(data, id);
    if (found) {
      decide();
      return compare(before, found.customer);
    }
    if (!isStillOpen(before.card)) return void decide();
    // Out of this reading it may be only on another page, or out of the filters.
    try {
      const queryKey = ["customers", "deal", id];
      const { parties } = await queryClient.fetchQuery({ queryKey, queryFn: ({ signal }) => readDeal(id, signal) });
      if (decide()) compare(before, parties.find(({ is_main }) => is_main) ?? parties[0]);
    } catch (error) {
      if (!refusalOf(error) || !decide() || !isStillOpen(before.card)) return;
      end((isTextLost) => {
        const notice = `Este negócio não está mais disponível.${isTextLost ? " O que você digitou não foi salvo." : ""}`;
        toast.warning(notice, lastingNotice);
      });
    }
  });

  useLayoutEffect(() => () => leave(), []);
  useEffect(
    () =>
      queryClient.getQueryCache().subscribe((event) => {
        if (event.type !== "updated" || event.action.type !== "success" || event.action.manual) return;
        const [scope, area] = event.query.queryKey;
        if (scope === "customers" && (area === "board" || area === "deals")) void check(event.query.state.data);
      }),
    [queryClient],
  );
}
