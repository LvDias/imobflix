"use client";

import { Fragment, useRef, useState } from "react";
import { FormSheet } from "@/components/shared/form-sheet";
import { focusHeadingIfLost, type HeadingRef } from "../../shared/components/record-sheet";
import type { Commission } from "../api/commissions";
import { closedOnText, dealName } from "../texts";

export type ShowFrom = (trigger: HTMLElement, commission: Commission) => void;

export function useCommissionSheet() {
  const [{ commission, opening }, setShown] = useState<{ commission?: Commission; opening: number }>({ opening: 0 });
  const [open, setOpen] = useState(false);
  const triggerRef = useRef<HTMLElement>(null);
  const showFrom: ShowFrom = (trigger, next) => {
    triggerRef.current = trigger;
    setShown((last) => ({ commission: next, opening: last.opening + 1 }));
    setOpen(true);
  };
  return { commission, opening, open, showFrom, close: () => setOpen(false), triggerRef };
}

export function CommissionSheet({
  sheet: { commission, opening, open, close, triggerRef },
  title,
  headingRef,
  children,
}: {
  sheet: ReturnType<typeof useCommissionSheet>;
  title: string;
  headingRef: HeadingRef;
  children: (commission: Commission) => React.ReactNode;
}) {
  if (!commission) return null;
  const closedOn = closedOnText(commission);
  return (
    <FormSheet
      title={title}
      description={closedOn ?? dealName(commission)}
      open={open}
      startsAtTitle
      onOpenChange={(next) => !next && close()}
      onCloseAutoFocus={() => {
        if (triggerRef.current?.isConnected) triggerRef.current.focus();
        focusHeadingIfLost(headingRef);
      }}
    >
      {closedOn && <p className="text-sm font-semibold wrap-anywhere">{dealName(commission)}</p>}
      <Fragment key={opening}>{children(commission)}</Fragment>
    </FormSheet>
  );
}
