"use client";

import { useState } from "react";
import { focusNext } from "@/components/shared/focus-next";
import { FormSheet } from "@/components/shared/form-sheet";

export type HeadingRef = React.RefObject<HTMLHeadingElement | null>;

export function focusHeadingIfLost(headingRef: HeadingRef) {
  setTimeout(() => {
    focusNext(null, headingRef.current);
  });
}

export function RecordSheet({
  trigger,
  title,
  description,
  headingRef,
  children,
}: {
  trigger: React.ReactElement;
  title: string;
  description?: string;
  headingRef: HeadingRef;
  children: (close: () => void) => React.ReactNode;
}) {
  const [open, setOpen] = useState(false);
  return (
    <FormSheet
      trigger={trigger}
      title={title}
      description={description}
      open={open}
      onOpenChange={setOpen}
      onCloseAutoFocus={() => focusHeadingIfLost(headingRef)}
    >
      {children(() => setOpen(false))}
    </FormSheet>
  );
}
