import { useEffect, useEffectEvent, useRef } from "react";
import { toast } from "sonner";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { shownTitle } from "@/components/shared/shown-element";
import { useCanSeeDocuments } from "./identity-fields";

// The page stays when the person does not see documents any more, but the documents and the files leave it, with a sheet that
// may be open. `onLost` answers whether that sheet had something typed.
export function useLostDocuments(onLost?: () => boolean) {
  const canSee = useCanSeeDocuments();
  const couldSee = useRef(false);
  const lose = useEffectEvent(() => {
    if (onLost?.()) toast.warning("O que você digitou não foi salvo.", lastingNotice);
  });
  useEffect(() => {
    const isLost = couldSee.current && !canSee;
    couldSee.current = canSee;
    if (!isLost) return;
    lose();
    // After the sheet that closed says where it leaves the focus.
    const timer = setTimeout(() => {
      if (document.activeElement === document.body) shownTitle()?.focus();
    });
    return () => clearTimeout(timer);
  }, [canSee]);
}
