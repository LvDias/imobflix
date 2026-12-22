import { Money } from "@/components/shared/money-text";
import type { Charge } from "../api/charges";
import { endedText } from "./charge-facts";
import { SavedCharge } from "./saved-charge";

export function EndedCharge({ charge, onClose }: { charge: Charge; onClose: () => void }) {
  return (
    <>
      <div className="space-y-1 text-sm">
        <p className="font-semibold">{endedText(charge)}</p>
        <p>
          Valor de referência: <Money cents={charge.amount} />
        </p>
        <p className="text-muted-foreground">Uma cobrança encerrada não pode ser reaberta.</p>
      </div>
      <SavedCharge charge={charge} onClose={onClose} />
    </>
  );
}
