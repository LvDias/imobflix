import { useEffect, useEffectEvent, useLayoutEffect } from "react";
import type { FormState } from "react-hook-form";
import { toast } from "sonner";
import { focusNext } from "./focus-next";
import { lastingNotice } from "./lasting-notice";

export type OnTyped = (isTyped: boolean) => void;

// What would be lost if the sheet went away now. What is being sent says by itself what came of it.
export function useTyped({ isDirty, isSubmitting }: Pick<FormState<object>, "isDirty" | "isSubmitting">, onTyped: OnTyped) {
  useLayoutEffect(() => onTyped(isDirty && !isSubmitting), [isDirty, isSubmitting, onTyped]);
}

// For a sheet whose reading does not outlive the 5 minutes of the cache: it left the page with the reading, and would open
// again without what was typed.
export function useLostReading(
  { isTyped, sheet }: { isTyped: boolean; sheet: { open: boolean; onOpenChange: (open: boolean) => void } },
  isRead: boolean,
  headingRef: React.RefObject<HTMLElement | null>,
) {
  const lose = useEffectEvent(() => {
    if (!sheet.open) return false;
    if (isTyped) toast.warning("O que você digitou não foi salvo.", lastingNotice);
    sheet.onOpenChange(false);
    return true;
  });
  useEffect(() => {
    if (isRead || !lose()) return;
    // After the sheet says where it leaves the focus.
    const timer = setTimeout(() => focusNext(null, headingRef.current));
    return () => clearTimeout(timer);
  }, [headingRef, isRead]);
}
