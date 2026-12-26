import { useRef, useState } from "react";
import { toast, type ExternalToast } from "sonner";
import { failureText, isStale, isTermsOutdated, maybeDone } from "@/components/shared/failure-text";
import { isUnconfirmed, useSheetPlace, useSheetRefused } from "@/components/shared/form-sheet";
import { notFoundText } from "@/components/shared/messages";
import { ApiError } from "@/lib/api/client";
import { dealGone, forgetDelivered, type ErasureNotice } from "@/features/customers/shared/api/erasure";
import { takesData } from "@/features/customers/shared/components/hold";
import type { components } from "@/lib/api/schema";
import { useClosingWrites, type Deal } from "../api/use-closing";

export const changedElsewhere = "Este negócio mudou em outro lugar.";

export const inClosedSheet = (element: HTMLElement | null) =>
  !element || element.closest("[data-state=closed]") !== null;

export const lateFailureText = (error: Error, staleText: string) =>
  error instanceof ApiError && error.status === 409 ? staleText : failureText(error);

function lastWord(error: unknown, forbidden: string | undefined) {
  if (!(error instanceof ApiError)) return;
  if (error.status === 404) return notFoundText("este negócio");
  if (error.status === 403) return isTermsOutdated(error) ? undefined : forbidden;
  if (error.status === 409 && error.detail?.code === "refused") return error.detail.message;
}

export const hasEnded = ({ closed_on, loss_reason }: Pick<Deal, "closed_on" | "loss_reason">) =>
  Boolean(closed_on || loss_reason);

type Hold = components["schemas"]["DealHoldDto"] | null;
type Finish = ExternalToast & { hasLeft?: boolean; hold?: Hold; link?: { label: string; href: string } };

export function useEnding({
  dealId,
  forbidden,
  undone,
  rootRef,
  onFinished,
  onUnsure,
}: {
  dealId: string;
  forbidden?: string;
  undone: string;
  rootRef: React.RefObject<HTMLElement | null>;
  onFinished: (hasLeft?: boolean) => void;
  onUnsure: () => void;
}) {
  const { refresh } = useClosingWrites(dealId);
  const [failure, setFailure] = useState<Error>();
  const [unconfirmed, setUnconfirmed] = useState<string>();
  const finished = useRef(false);
  const wasLost = useRef(false);
  // React lets go of the ref when the page is left behind.
  const sender = useRef<HTMLElement>(null);
  // The sheet stays as if it were still sending until it goes away.
  const [isFinished, setFinished] = useState(false);
  const placeOf = useSheetPlace();
  const refused = useSheetRefused();

  function end() {
    finished.current = true;
    setFinished(true);
  }

  async function leave(hasLeft = false) {
    end();
    await refresh(hasLeft);
  }

  function deliver(hold: NonNullable<Hold>, notice: ErasureNotice, hasLeft: boolean) {
    end();
    const onDealPage = window.location.pathname === `/negocios/${dealId}`;
    const here = window.location.pathname + window.location.search;
    const path = hasLeft && onDealPage ? "/negocios" : inClosedSheet(rootRef.current) ? undefined : here;
    forgetDelivered(dealId, hold, notice, path, sender.current);
  }

  return {
    failure,
    unconfirmed,
    isFinished,
    async attempt<Result>(
      request: () => Promise<Result>,
      showsInField: (error: unknown) => boolean = () => false,
      shownHold?: Hold,
      // What an ending without an answer may have done.
      done?: string,
    ) {
      if (finished.current) return;
      setFailure(undefined);
      sender.current = rootRef.current;
      try {
        return await request();
      } catch (error) {
        if (shownHold && takesData(shownHold) && error instanceof ApiError && error.status === 404) {
          deliver(shownHold, dealGone, true);
          return;
        }
        const reason = lastWord(error, forbidden);
        if (reason) {
          await leave();
          toast.error(reason);
          onFinished();
          return;
        }
        const unsure = done && maybeDone(error, done, "confira o negócio antes de repetir");
        if (unsure && error instanceof Error && isUnconfirmed(error)) {
          wasLost.current = true;
          onUnsure();
        }
        const place = placeOf();
        if (place === "shown" || place === "hidden") refused(error);
        if (place === "closed") await leave();
        if (place !== "shown" && error instanceof Error) {
          toast.error(
            // After a lost answer, the change elsewhere may be that same ending.
            unsure && (isUnconfirmed(error) || (wasLost.current && isStale(error)))
              ? unsure
              : lateFailureText(error, `${undone}: ele mudou em outro lugar antes.`),
          );
        }
        // Still open on the page left behind: whoever comes back finds it there too.
        if (place !== "closed" && !showsInField(error) && error instanceof Error) {
          setFailure(error);
          setUnconfirmed(unsure);
        }
      }
    },
    async finish(text: string, { hasLeft = false, hold, link, ...options }: Finish = {}) {
      if (hold && takesData(hold)) {
        deliver(hold, link ? { text, link } : text, hasLeft);
        return;
      }
      await leave(hasLeft);
      toast.success(text, options);
      onFinished(hasLeft);
    },
  };
}
