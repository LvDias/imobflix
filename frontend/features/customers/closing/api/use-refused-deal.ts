import { useContext, useEffectEvent, useLayoutEffect } from "react";
import { SheetPage } from "@/components/shared/form-sheet";
import { openSheet, sayDealGone } from "@/features/customers/shared/api/use-lost-participants";

// The page of a deal that the API refuses takes its own sheets away. From the board and the list, the sheet does it.
// `takeTyped` answers whether something typed already left the sheet.
export function useRefusedDeal(dealId: string, isRefused: boolean, close: () => void, takeTyped?: () => boolean) {
  const page = useContext(SheetPage);
  const end = useEffectEvent(() => {
    const wasTaken = takeTyped?.() ?? false;
    sayDealGone(dealId, wasTaken || (openSheet(undefined)?.isTyped ?? false));
    close();
  });
  // Before the sheet is drawn without what was typed in it.
  useLayoutEffect(() => {
    if (isRefused && page === undefined) end();
  }, [isRefused, page]);
}
