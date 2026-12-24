"use client";

import { useRef, useState } from "react";
import { toast } from "sonner";
import { FormSheet } from "@/components/shared/form-sheet";
import type { Stage } from "@/features/customers/shared/api/use-stages";
import type { Ending } from "@/features/customers/shared/components/stage-rules";
import type { components } from "@/lib/api/schema";
import { useClosingWrites, type Deal } from "../api/use-closing";
import { CloseForm } from "./close-form";
import { LoseForm } from "./lose-form";
import { ReopenForm } from "./reopen-form";
import { changedByOthers } from "./use-ending";

type EndingDeal = Deal | components["schemas"]["DealCardDto"];
export type EndingFormProps = {
  deal: EndingDeal;
  stage: Stage;
  onFinished: (hasLeft?: boolean) => void;
  onReload: () => Promise<unknown>;
};

const titles: Record<Ending, (customer: string) => string> = {
  close: (customer) => `Fechar negócio de ${customer}`,
  lose: (customer) => `Marcar negócio de ${customer} como perdido`,
  reopen: (customer) => `Reabrir negócio de ${customer}`,
};

function customerOf(deal: EndingDeal) {
  if ("customer" in deal) return deal.customer.name;
  return (deal.parties.find(({ is_main }) => is_main) ?? deal.parties[0])?.name ?? "";
}

export function EndingSheet({
  ending,
  deal,
  stage,
  onClose,
  onLeft,
}: {
  ending: Ending;
  deal: EndingDeal;
  stage: Stage;
  onClose: (hasLeft?: boolean) => void;
  // The deal left after the person had closed the sheet.
  onLeft?: () => void;
}) {
  const hasLeft = useRef(false);
  const isClosed = useRef(false);
  const { refresh, reload } = useClosingWrites(deal.id);
  const [open, setOpen] = useState(true);
  const [start, setStart] = useState({ deal, reloads: 0 });

  async function onReload() {
    const current = await reload();
    const stillFits = ending === "reopen" ? current.closed_on : !current.closed_on && !current.loss_reason;
    if (stillFits) {
      setStart(({ reloads }) => ({ deal: current, reloads: reloads + 1 }));
      return;
    }
    await refresh();
    toast.error(`${changedByOthers} A página já mostra a versão atual.`);
    setOpen(false);
  }

  function onFinished(left = false) {
    if (isClosed.current) {
      if (left) onLeft?.();
      return;
    }
    hasLeft.current = left;
    setOpen(false);
  }

  const form = { deal: start.deal, stage, onFinished, onReload };
  return (
    <FormSheet
      title={titles[ending](customerOf(deal))}
      open={open}
      startsAtTitle
      onOpenChange={setOpen}
      onCloseAutoFocus={(event) => {
        event.preventDefault();
        isClosed.current = true;
        onClose(hasLeft.current);
      }}
    >
      {ending === "close" && <CloseForm key={start.reloads} {...form} />}
      {ending === "lose" && <LoseForm key={start.reloads} {...form} />}
      {ending === "reopen" && <ReopenForm key={start.reloads} {...form} />}
    </FormSheet>
  );
}
