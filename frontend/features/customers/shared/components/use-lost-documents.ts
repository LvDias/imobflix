import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import type { FormState } from "react-hook-form";
import { toast } from "sonner";
import { focusNext } from "@/components/shared/focus-next";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { shownTitle } from "@/components/shared/shown-element";
import { useCanSeeDocuments } from "./identity-fields";
import { useSheet } from "./use-sheet";

export type OnTyped = (isTyped: boolean) => void;

// For a component that stays on the page when the person does not see documents any more, and whose sheet does not. The answer
// is for the form in that sheet to say, with `useTyped`, whether it holds something.
export function useLostDocuments(sheet: { open: boolean; onOpenChange: (open: boolean) => void }): OnTyped {
  const canSee = useCanSeeDocuments();
  const couldSee = useRef(false);
  const [isTyped, setTyped] = useState(false);
  const lose = useEffectEvent(() => {
    // A sheet that is closing may still say that it holds something.
    if (!sheet.open) return;
    const lost = "Você não tem mais acesso aos documentos.";
    toast.warning(isTyped ? `${lost} O que você digitou não foi salvo.` : lost, lastingNotice);
    sheet.onOpenChange(false);
  });
  useEffect(() => {
    const isLost = couldSee.current && !canSee;
    couldSee.current = canSee;
    if (!isLost) return;
    lose();
    // After the sheet that closed says where it leaves the focus.
    const timer = setTimeout(() => {
      focusNext(null, shownTitle());
    });
    return () => clearTimeout(timer);
  }, [canSee]);
  return setTyped;
}

// The control of a sheet that needs the documents, for the component that stays without them.
export function useDocumentSheet(headingRef: React.RefObject<HTMLElement | null>) {
  const control = useSheet(headingRef);
  return { ...control, onTyped: useLostDocuments(control.sheet) };
}

export type DocumentSheet = ReturnType<typeof useDocumentSheet>;

// What would be lost if the sheet went away now. What is being sent says by itself what came of it.
export function useTyped({ isDirty, isSubmitting }: Pick<FormState<object>, "isDirty" | "isSubmitting">, onTyped: OnTyped) {
  useLayoutEffect(() => onTyped(isDirty && !isSubmitting), [isDirty, isSubmitting, onTyped]);
}
