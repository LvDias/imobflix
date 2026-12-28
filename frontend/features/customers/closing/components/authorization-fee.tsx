import { useState } from "react";
import { useFormContext } from "react-hook-form";
import { formatMoney } from "@/components/shared/money";
import { Button } from "@/components/ui/button";
import { useAuthorizations, type Authorization } from "@/features/customers/properties/api/use-authorizations";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { calculatedFee, savedPercentage, type FeeValues } from "@/features/customers/shared/schemas/fee";
import { useCurrentUser } from "@/lib/session";
import type { Deal } from "../api/use-closing";

// Closing is a sale. Never an earlier one in the place of the last that started: its fee may not be the agreement anymore.
function inForceForSale(all: Authorization[] = []) {
  const [last] = all
    .filter(({ purpose, standing }) => purpose !== "rent" && standing !== "scheduled")
    .sort((a, b) => b.starts_on.localeCompare(a.starts_on) || b.created_at.localeCompare(a.created_at));
  return last && ["in_force", "expiring"].includes(last.standing) ? last : undefined;
}

// A reading that fails says nothing, and the closing goes on.
export function AuthorizationFee({ deal: { fee, linked_property: linked } }: { deal: Deal }) {
  const isOn = Boolean(useCurrentUser().data?.authorization_fee_hint_enabled);
  const { canRead } = usePropertyAccess();
  const canSeeDocuments = useCanSeeDocuments();
  const isAsked = isOn && canRead && canSeeDocuments && !fee && linked?.is_removed === false;
  const { data } = useAuthorizations(linked?.id ?? "", isAsked);
  const { clearErrors, getValues, setValue } = useFormContext<FeeValues>();
  const [isUsed, setIsUsed] = useState(false);

  const agreed = isAsked ? inForceForSale(data) : undefined;
  const isAmount = typeof agreed?.fee_cents === "number";
  const typed = isAmount ? formatMoney(agreed?.fee_cents ?? 0) : savedPercentage(agreed?.fee_percentage);
  if (!agreed || !typed) return null;
  const shown = isAmount ? `R$ ${typed}` : `${typed}%`;

  function use() {
    const [field, other] = isAmount
      ? (["fee_amount_cents", "fee_percentage"] as const)
      : (["fee_percentage", "fee_amount_cents"] as const);
    setValue("fee_typed", isAmount ? "amount_cents" : "percentage");
    setValue(field, typed, { shouldDirty: true });
    setValue(other, calculatedFee(getValues()), { shouldDirty: true });
    clearErrors(["fee_amount_cents", "fee_percentage"]);
    setIsUsed(true);
  }

  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-2 text-sm">
      <p>
        Honorários na autorização{agreed.purpose === "sale_and_rent" && ", para venda e locação"}: {shown}
      </p>
      <Button type="button" variant="outline" className="h-11 md:h-9" onClick={use}>
        Usar {shown}
      </Button>
      <p role="status" className="sr-only">
        {isUsed && "Honorários da autorização preenchidos."}
      </p>
    </div>
  );
}
