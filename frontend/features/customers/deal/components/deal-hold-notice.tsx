"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { focusOnMount } from "@/components/shared/failure-text";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { FormAlert } from "@/components/shared/form-alert";
import { Button } from "@/components/ui/button";
import { dealGone, forgetDelivered } from "@/features/customers/shared/api/erasure";
import { HoldNotice, isLeavingRefusal, leavingChanged, leavingKey, takesData } from "@/features/customers/shared/components/hold";
import { capitalized, deliveredText, departureText, whoLeaves } from "@/features/customers/shared/components/hold-texts";
import { useCanManagePrivacy } from "@/features/customers/shared/components/identity-fields";
import { ApiError } from "@/lib/api/client";
import { useDealWrites, type Deal } from "../api/use-deal";
import { watchRelease } from "../api/watch-release";
import { dealsPath, useBackToDeals } from "./back-to-deals";
import type { AskFirst } from "./description-section";
import { useFailureReport } from "./failure-report";

type HeldDeal = Deal & { hold: NonNullable<Deal["hold"]> };
const isHeld = (deal: Deal): deal is HeldDeal => Boolean(deal.hold);

function whatHappens(deal: HeldDeal) {
  const { broker_name: broker, customer_leaves, deal_leaves } = deal.hold;
  const left = `${broker ?? "O corretor"} saiu da imobiliária`;
  const broughtAndLeft = `${broker ? `${broker}, que trouxe este cliente,` : "O corretor que trouxe este cliente"} saiu da imobiliária`;
  const { names, withDeal, many, onlyMain, stays } = whoLeaves(deal);
  if (deal_leaves && customer_leaves) {
    const both = onlyMain ? "o cliente e o negócio" : withDeal;
    return `${broughtAndLeft}. Se o negócio não fechar até lá, ${both} são entregues ao corretor.${onlyMain || !stays ? "" : ` ${stays}`} Use os dados do cliente só para este negócio.`;
  }
  if (deal_leaves) {
    return `${broughtAndLeft}. Se o negócio não fechar até lá, ele é entregue ao corretor. O cliente continua, por causa de outro negócio retido.`;
  }
  if (customer_leaves) {
    return `${left}. Quando o negócio terminar, ou no fim do prazo, ${names} ${many ? "são entregues" : "é entregue"} ao corretor. O negócio continua na imobiliária.`;
  }
  return `${left} e pode ter comissão neste negócio. O negócio continua na imobiliária depois do prazo.`;
}

export function DealHoldNotice({ deal, askFirst }: { deal: Deal; askFirst: AskFirst }) {
  const canRelease = useCanManagePrivacy();
  if (!isHeld(deal)) return null;
  return (
    <HoldNotice until={deal.hold.until} action={canRelease && <Release deal={deal} askFirst={askFirst} />}>
      {whatHappens(deal)}
      {deal.hold.property_leaves &&
        " Quando o negócio terminar, ou no fim do prazo, um imóvel do corretor também sai da imobiliária."}
    </HoldNotice>
  );
}

const titleRef = {
  get current() {
    return document.querySelector("h1");
  },
};

function Release({ deal, askFirst }: { deal: HeldDeal; askFirst: AskFirst }) {
  const queryClient = useQueryClient();
  const { release, reload } = useDealWrites(deal.id);
  const report = useFailureReport(deal.id);
  const { leave } = useBackToDeals();
  const pending = useRef(false);
  const [isPending, setPending] = useState(false);
  const [changes, setChanges] = useState(0);
  const alertRef = useRef<HTMLDivElement>(null);
  // The same function at every render: with a new one, React calls it again and the warning takes the focus from who types.
  const showAlert = useCallback((element: HTMLDivElement | null) => {
    alertRef.current = element;
    focusOnMount(element);
  }, []);
  const key = leavingKey(deal.hold);
  // What the open question says would leave. When a read changes that, the question closes and the warning takes its place.
  const [asked, setAsked] = useState<string>();
  if (asked !== undefined && asked !== key) {
    setAsked(undefined);
    setChanges(changes + 1);
  }
  const main = deal.parties.find(({ is_main }) => is_main) ?? deal.parties[0];
  const leaving = departureText(deal, "agora");

  async function confirm() {
    if (pending.current) return;
    pending.current = true;
    setPending(true);
    setChanges(0);
    try {
      await release(deal);
      const done = leaving ? deliveredText("Negócio liberado", deal) : "Negócio liberado. O cliente continua na imobiliária.";
      if (takesData(deal.hold)) {
        const onDealPage = window.location.pathname === `${dealsPath}/${deal.id}`;
        const path = deal.hold.deal_leaves ? dealsPath : `${dealsPath}/${deal.id}`;
        forgetDelivered(deal.id, deal.hold, done, onDealPage ? path : undefined);
        return;
      }
      toast.success(done);
      if (deal.hold.deal_leaves) leave();
      else titleRef.current?.focus();
    } catch (error) {
      if (takesData(deal.hold) && error instanceof ApiError && error.status === 404) {
        const onDealPage = window.location.pathname === `${dealsPath}/${deal.id}`;
        forgetDelivered(deal.id, deal.hold, dealGone, onDealPage ? dealsPath : undefined);
        return;
      }
      if (isLeavingRefusal(error)) {
        const isRead = await reload().then(() => true, () => false);
        if (isRead) setChanges((turn) => turn + 1);
        else await report(error);
      } else {
        // Of the hold that was sent: the one read again may not say any more who left.
        const cleaning = takesData(deal.hold) ? watchRelease(queryClient, deal, deal.hold) : undefined;
        await report(error, {
          what: "o negócio foi liberado",
          next: "confira em Negócios antes de repetir",
          saysIt(read) {
            if (cleaning) return cleaning.isOver();
            if (read !== "gone") return false;
            toast.warning(dealGone.warning, lastingNotice);
            leave();
            return true;
          },
        });
        if (cleaning?.isOver()) return;
      }
    }
    pending.current = false;
    setPending(false);
  }

  const button = (
    <Button
      variant="outline"
      className="h-11 w-full text-destructive aria-disabled:opacity-50 md:h-9 md:w-fit"
      aria-disabled={isPending}
      onClick={(event) => {
        const { currentTarget } = event;
        if (isPending) event.preventDefault();
        else if (leaving && askFirst.current) {
          event.preventDefault();
          askFirst.current(() => currentTarget.click());
        }
        else if (!leaving) void confirm();
      }}
    >
      {isPending ? "Liberando…" : "Liberar"} <span className="sr-only">negócio de {main?.name}</span>
    </Button>
  );
  return (
    <div className="mt-3 space-y-3">
      {changes > 0 && (
        <div key={changes} ref={showAlert} tabIndex={-1}>
          <FormAlert>{leavingChanged}</FormAlert>
        </div>
      )}
      {leaving ? (
        <ConfirmDialog
          key={`ask-${changes}`}
          onOpenChange={(open) => setAsked(open ? key : undefined)}
          trigger={button}
          title={`Liberar o negócio de ${main?.name}?`}
          description={`${capitalized(leaving.what)} ${leaving.rest}`}
          confirmLabel="Liberar"
          cancelLabel="Voltar"
          onConfirm={() => void confirm()}
          headingRef={{
            get current() {
              return alertRef.current ?? titleRef.current;
            },
          }}
        />
      ) : (
        button
      )}
    </div>
  );
}
