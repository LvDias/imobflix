import { useContext, useEffectEvent, useLayoutEffect } from "react";
import { SheetPage } from "@/components/shared/form-sheet";
import { textLost } from "@/components/shared/text-loss";
import { afterSending, sayDealGone } from "@/features/customers/shared/api/use-lost-participants";

// The page of a deal that the API refuses takes its own sheets away. From the board and the list, the sheet does it.
// `takeTyped` answers whether something typed already left the sheet.
export function useRefusedDeal(dealId: string, isRefused: boolean, close: () => void, takeTyped?: () => boolean) {
  const page = useContext(SheetPage);
  const end = useEffectEvent(() => {
    afterSending(undefined, (loss) => {
      const wasTaken = takeTyped?.() ?? false;
      sayDealGone(dealId, loss ?? (wasTaken ? textLost : undefined));
      close();
    });
  });
  // Before the sheet is drawn without what was typed in it.
  useLayoutEffect(() => {
    if (isRefused && page === undefined) end();
  }, [isRefused, page]);
}
