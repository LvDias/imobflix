import { useEffect, useEffectEvent } from "react";
import { toast } from "sonner";
import { lastingNotice } from "@/components/shared/lasting-notice";

// In place of what the API does not give any more. Asking again would bring the same, so there is nothing to press.
// `takeTyped` answers whether the data that went away had something typed, and forgets it: the loss is said once.
export function RefusedWhileEnding({ what, takeTyped }: { what: "negócio" | "cliente"; takeTyped: () => boolean }) {
  const sayLoss = useEffectEvent(() => {
    if (takeTyped()) toast.warning("O que você digitou não foi salvo.", lastingNotice);
  });
  useEffect(() => sayLoss(), []);
  return (
    <p role="alert" className="text-sm">
      Este {what} não está mais disponível.
    </p>
  );
}
