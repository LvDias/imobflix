import { useEffect, useEffectEvent } from "react";
import { toast } from "sonner";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { textLost } from "@/features/customers/shared/api/use-lost-participants";

// In place of what the API does not give any more. Asking again would bring the same, so there is nothing to press.
// `takeTyped` answers whether the data that went away had something typed, and forgets it: the loss is said once.
export function RefusedWhileEnding({ takeTyped }: { takeTyped: () => boolean }) {
  const sayLoss = useEffectEvent(() => {
    if (takeTyped()) toast.warning(textLost, lastingNotice);
  });
  useEffect(() => sayLoss(), []);
  return (
    <p role="alert" className="text-sm">
      Este cliente não está mais disponível.
    </p>
  );
}
