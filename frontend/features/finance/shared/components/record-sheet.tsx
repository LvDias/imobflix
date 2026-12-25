"use client";

import { useInsertionEffect, useState } from "react";
import { focusNext } from "@/components/shared/focus-next";
import { FormSheet } from "@/components/shared/form-sheet";

export type HeadingRef = React.RefObject<HTMLHeadingElement | null>;

export function focusHeadingIfLost(headingRef: HeadingRef) {
  setTimeout(() => {
    focusNext(null, headingRef.current);
  });
}

// For a sheet whose state outlives it, in the page: with another book, it must not open again. Hiding the page does not undo
// this effect, and the sheet comes back with what was typed.
export function useClosedWhenGone(setOpen: (open: boolean) => void) {
  useInsertionEffect(() => () => queueMicrotask(() => setOpen(false)), [setOpen]);
}

export function RecordSheet({
  trigger,
  title,
  noticeName,
  description,
  headingRef,
  children,
}: {
  trigger: React.ReactElement;
  title: string;
  // As in FormSheet: what somebody wrote as a name may be of a person.
  noticeName?: string;
  description?: string;
  headingRef: HeadingRef;
  children: (close: () => void) => React.ReactNode;
}) {
  const [open, setOpen] = useState(false);
  return (
    <FormSheet
      trigger={trigger}
      title={title}
      noticeName={noticeName}
      description={description}
      open={open}
      onOpenChange={setOpen}
      onCloseAutoFocus={() => focusHeadingIfLost(headingRef)}
    >
      {children(() => setOpen(false))}
    </FormSheet>
  );
}
