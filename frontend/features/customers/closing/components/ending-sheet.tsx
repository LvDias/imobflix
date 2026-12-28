"use client";

import { useContext, useRef, useState } from "react";
import { toast } from "sonner";
import { FormSheet, SheetPage } from "@/components/shared/form-sheet";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { openSheet } from "@/features/customers/shared/api/use-lost-participants";
import type { Stage } from "@/features/customers/shared/api/use-stages";
import { isRental } from "@/features/customers/shared/components/history-text";
import type { Ending } from "@/features/customers/shared/components/stage-rules";
import type { components } from "@/lib/api/schema";
import { useClosingWrites, type Deal } from "../api/use-closing";
import { CloseForm } from "./close-form";
import { LoseForm } from "./lose-form";
import { ReopenForm } from "./reopen-form";
import { changedElsewhere, hasEnded } from "./use-ending";

type EndingDeal = Deal | components["schemas"]["DealCardDto"];
export type EndingFormProps = {
  deal: EndingDeal;
  stage: Stage;
  onFinished: (hasLeft?: boolean) => void;
  onReload: () => Promise<unknown>;
  // The answer was lost: the deal may have ended.
  onUnsure: () => void;
};

const titles: Record<Ending, (customer: string) => string> = {
  close: (customer) => `Fechar negócio de ${customer}`,
  lose: (customer) => `Marcar negócio de ${customer} como perdido`,
  reopen: (customer) => `Reabrir negócio de ${customer}`,
};

const noticeNames: Record<Ending, string> = {
  close: "Fechar negócio",
  lose: "Marcar negócio como perdido",
  reopen: "Reabrir negócio",
};

function customerOf(deal: EndingDeal) {
  if ("customer" in deal) return deal.customer.name;
  return (deal.parties.find(({ is_main }) => is_main) ?? deal.parties[0])?.name ?? "";
}

export function EndingSheet({
  ending,
  deal,
  stage,
  open,
  onOpenChange,
  onClose,
  onLeft,
}: {
  ending: Ending;
  deal: EndingDeal;
  stage: Stage;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  // The sheet left the screen, and the focus goes back to the page.
  onClose: (hasLeft?: boolean) => void;
  // The deal left after the person had closed the sheet.
  onLeft?: () => void;
}) {
  const page = useContext(SheetPage);
  const hasLeft = useRef(false);
  const isClosed = useRef(false);
  const isUnsure = useRef(false);
  const { refresh, reload } = useClosingWrites(deal.id);
  const [start, setStart] = useState({ deal, reloads: 0 });

  async function onReload() {
    const current = await reload();
    const stillFits = ending === "reopen" ? current.closed_on : !hasEnded(current);
    if (stillFits) {
      setStart(({ reloads }) => ({ deal: current, reloads: reloads + 1 }));
      return;
    }
    await refresh();
    const loss = isClosed.current ? undefined : openSheet(page)?.loss;
    const notice = `${changedElsewhere} A página já mostra a versão atual.`;
    if (loss) toast.error(`${notice} ${loss}`, lastingNotice);
    else toast.error(notice);
    if (!isClosed.current) onOpenChange(false);
  }

  function onFinished(left = false) {
    isUnsure.current = false;
    if (isClosed.current) {
      if (left) onLeft?.();
      return;
    }
    hasLeft.current = left;
    onOpenChange(false);
  }

  const isRented = ending === "close" && isRental(deal);
  const form = { deal: start.deal, stage, onFinished, onReload, onUnsure: () => void (isUnsure.current = true) };
  return (
    <FormSheet
      title={isRented ? `Marcar negócio de ${customerOf(deal)} como alugado` : titles[ending](customerOf(deal))}
      noticeName={isRented ? "Marcar negócio como alugado" : noticeNames[ending]}
      open={open}
      startsAtTitle
      onOpenChange={onOpenChange}
      onCloseAutoFocus={(event) => {
        event.preventDefault();
        // Also when Next hides the page, with the sheet still open.
        if (open) return;
        isClosed.current = true;
        // Whoever goes to check the deal must see it as it is. Not before: read under the open form, it would take what was typed.
        if (isUnsure.current) void refresh();
        onClose(hasLeft.current);
      }}
    >
      {ending === "close" && <CloseForm key={start.reloads} {...form} />}
      {ending === "lose" && <LoseForm key={start.reloads} {...form} />}
      {ending === "reopen" && <ReopenForm key={start.reloads} {...form} />}
    </FormSheet>
  );
}
