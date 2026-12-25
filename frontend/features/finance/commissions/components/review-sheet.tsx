"use client";

import { useRef, useState } from "react";
import { FormSheet } from "@/components/shared/form-sheet";
import type { Book } from "../../shared/api/use-books";
import { focusHeadingIfLost, type HeadingRef } from "../../shared/components/record-sheet";
import type { Commission } from "../api/commissions";
import { closedAgain, closedOnText, dealName } from "../texts";
import { ReviewForm } from "./review-form";

export type ShowFrom = (trigger: HTMLElement, commission: Commission) => void;

export function useReviewSheet() {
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

export function ReviewSheet({
  sheet: { commission, opening, open, close, triggerRef },
  books,
  headingRef,
}: {
  sheet: ReturnType<typeof useReviewSheet>;
  books: Book[];
  headingRef: HeadingRef;
}) {
  if (!commission || books.length === 0) return null;
  const closedOn = closedOnText(commission);
  return (
    <FormSheet
      title="Revisar comissão"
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
      {commission.has_other_issue && <p className="text-sm">{closedAgain}</p>}
      <ReviewForm key={opening} commission={commission} books={books} headingRef={headingRef} onClose={close} />
    </FormSheet>
  );
}
