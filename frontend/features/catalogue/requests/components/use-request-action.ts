import { notifyManager } from "@tanstack/react-query";
import { useState } from "react";
import { toast } from "sonner";
import { failureText } from "@/components/shared/failure-text";
import { focusNext, useAfterRedraw } from "@/components/shared/focus-next";
import { dropDoubt, saidDoubt } from "@/components/shared/lasting-notice";
import { rereadAfter } from "@/components/shared/read-again";
import { shownElement } from "@/components/shared/shown-element";
import { useRequestWrites } from "../api/use-requests";
import { cardId, nextWaiting } from "./next-card";
import { changedText, hasChanged } from "./words";

export type Act = (
  requestId: string,
  write: () => Promise<unknown>,
  // `what` completes "Não deu para confirmar se". `closed`: when the question before it has left the screen.
  texts: { done: string; what: string; closed?: Promise<void> },
) => Promise<void>;

// For what has no sheet: "Não liberar", "Encerrar acesso" and "Retirar pedido", one at a time. It is of the list, which
// stays when the card leaves.
export function useRequestAction(headingRef: React.RefObject<HTMLElement | null>) {
  const { reload } = useRequestWrites();
  const [isBusy, setBusy] = useState(false);
  const afterRedraw = useAfterRedraw();

  const act: Act = async (requestId, write, { done, what, closed }) => {
    if (isBusy) return;
    setBusy(true);
    const card = shownElement(`#${cardId(requestId)}`);
    const next = nextWaiting(card);
    let refusal: unknown;
    try {
      await write();
      dropDoubt(requestId);
      toast.success(done);
    } catch (error) {
      refusal = error;
      const isTold = saidDoubt(error, requestId, what, "confira na lista antes de repetir");
      if (!isTold && error instanceof Error) toast.error(hasChanged(error) ? changedText : failureText(error));
    }
    await closed;
    await rereadAfter(reload, refusal);
    // The list hears of the reading in a timer.
    await new Promise<void>((resolve) => notifyManager.schedule(resolve));
    setBusy(false);
    afterRedraw(() => {
      const isStillThere = card?.isConnected && card.contains(document.activeElement);
      if (!refusal || !isStillThere) focusNext(card, next() ?? headingRef.current);
    });
  };
  return { act, isBusy };
}
