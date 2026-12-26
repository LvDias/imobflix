"use client";

import { Fragment, useRef, useState } from "react";
import { FormSheet } from "@/components/shared/form-sheet";
import { focusHeadingIfLost, useClosedWhenGone, type HeadingRef } from "../../shared/components/record-sheet";
import type { Charge } from "../api/charges";
import { ChargeForm } from "./charge-form";
import { EndedCharge } from "./ended-charge";
import { PaymentForm } from "./payment-form";

type Shown = { mode: "new"; charge?: undefined } | { mode: "edit" | "pay"; charge: Charge; startsAtPaidUntil?: boolean };

export type ChargeSheetState = ReturnType<typeof useChargeSheet>;

export function useChargeSheet() {
  const [shown, setShown] = useState<Shown & { opening: number }>();
  const [open, setOpen] = useState(false);
  const triggerRef = useRef<HTMLElement>(null);

  const show = (next: Shown) => {
    setShown((last) => ({ ...next, opening: (last?.opening ?? 0) + 1 }));
    setOpen(true);
  };
  const showFrom = (trigger: HTMLElement, next: Shown) => {
    triggerRef.current = trigger;
    show(next);
  };
  return { shown, open, setOpen, show, showFrom, triggerRef };
}

const titleOf = ({ mode, charge }: Shown) => {
  if (mode === "new") return "Nova cobrança";
  return mode === "pay" ? `Registrar pagamento de ${charge.name}` : charge.name;
};

const noticeNames = { new: "Nova cobrança", edit: "Cobrança", pay: "Registrar pagamento" };

export function ChargeSheet({
  sheet: { shown, open, setOpen, show, triggerRef },
  book,
  headingRef,
}: {
  sheet: ChargeSheetState;
  book: { id: string; label: string };
  headingRef: HeadingRef;
}) {
  useClosedWhenGone(setOpen);

  if (!shown) return null;
  const { mode, charge, opening } = shown;
  const form = { headingRef, onClose: () => setOpen(false) };
  return (
    <FormSheet
      title={titleOf(shown)}
      noticeName={noticeNames[mode]}
      description={`Livro: ${book.label}`}
      open={open}
      onOpenChange={setOpen}
      onCloseAutoFocus={() => {
        if (triggerRef.current?.isConnected) triggerRef.current.focus();
        focusHeadingIfLost(headingRef);
      }}
    >
      <Fragment key={opening}>
        {mode === "pay" && (
          <PaymentForm
            {...form}
            charge={charge}
            onPaidUntil={() => show({ mode: "edit", charge, startsAtPaidUntil: true })}
          />
        )}
        {mode === "edit" && charge.status === "ended" && <EndedCharge charge={charge} onClose={form.onClose} />}
        {(mode === "new" || (mode === "edit" && charge.status !== "ended")) && (
          <ChargeForm
            {...form}
            bookId={book.id}
            charge={charge}
            startsAtPaidUntil={mode === "edit" && shown.startsAtPaidUntil}
            onPay={() => charge && show({ mode: "pay", charge })}
          />
        )}
      </Fragment>
    </FormSheet>
  );
}
