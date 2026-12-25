import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import { toast } from "sonner";
import { focusNext } from "@/components/shared/focus-next";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { shownTitle } from "@/components/shared/shown-element";
import { lossInSheets, textLossWasSaid, textLost } from "@/components/shared/text-loss";
import type { OnTyped } from "@/components/shared/use-lost-reading";
import { currentUserKey, type useCurrentUser } from "@/lib/session";
import { useCanSeeDocuments } from "./identity-fields";
import { useSheet } from "./use-sheet";

export { useTyped, type OnTyped } from "@/components/shared/use-lost-reading";

type OpenSheet = { open: boolean; onOpenChange: (open: boolean) => void };

// For a component that stays on the page when the person does not see documents any more, and whose sheet does not. The answer
// is for the form in that sheet to say, with `useTyped`, whether it holds something.
export function useLostDocuments(sheet: OpenSheet): OnTyped {
  const [isTyped, setTyped] = useState(false);
  useCloseWithoutDocuments(sheet, isTyped);
  return setTyped;
}

function useCloseWithoutDocuments(sheet: OpenSheet, isTyped: boolean) {
  const queryClient = useQueryClient();
  const canSee = useCanSeeDocuments();
  const couldSee = useRef(false);
  const lose = useEffectEvent(() => {
    // A sheet that is closing may still say that it holds something.
    if (!sheet.open) return;
    const lost = "Você não tem mais acesso aos documentos.";
    // The sheet knows of a failure before its form is drawn with it.
    const loss = lossInSheets(undefined, { onlyShown: true }) ?? (isTyped ? textLost : undefined);
    toast.warning(loss ? `${lost} ${loss}` : lost, lastingNotice);
    if (loss) textLossWasSaid();
    sheet.onOpenChange(false);
  });
  useEffect(() => {
    // A page on the way back runs this as it was last drawn, before it knows what changed behind it. The section may leave
    // with the reading in the next drawing, so this is the only moment to say it.
    const user = queryClient.getQueryData<ReturnType<typeof useCurrentUser>["data"]>(currentUserKey);
    const stillCan = canSee && (user?.workspace?.permissions.includes("customer:document") ?? canSee);
    const isLost = (couldSee.current || canSee) && !stillCan;
    couldSee.current = stillCan;
    if (!isLost) return;
    lose();
    // After the sheet that closed says where it leaves the focus, also when the section left with it.
    setTimeout(() => focusNext(null, shownTitle()));
  }, [canSee, queryClient]);
}

// The control of a sheet that needs the documents, for the component that stays without them.
export function useDocumentSheet(headingRef: React.RefObject<HTMLElement | null>) {
  const control = useSheet(headingRef);
  const [isTyped, onTyped] = useState(false);
  useCloseWithoutDocuments(control.sheet, isTyped);
  return { ...control, isTyped, onTyped };
}

export type DocumentSheet = ReturnType<typeof useDocumentSheet>;
