"use client";

import { Info } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { failureText } from "@/components/shared/failure-text";
import { dropDoubt, saidDoubt } from "@/components/shared/lasting-notice";
import { changeNotSaved } from "@/components/shared/messages";
import { shownTitle } from "@/components/shared/shown-element";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { usePropertyWrites, type Property } from "../../shared/api/use-properties";
import { hasRent, hasSale, statuses } from "../../shared/options";
import type { DealSlots } from "./deal-slots";

// The status never changes by itself when a deal is closed.
export function SoldNotice({ property, Deals }: { property: Property; Deals: DealSlots["Counts"] }) {
  const { reload, setStatus } = usePropertyWrites();
  const [saving, setSaving] = useState(false);
  if (property.anonymized_at || property.status === "sold" || !hasSale(property.purpose)) return null;

  async function markSold() {
    if (saving) return;
    setSaving(true);
    const doubt = `sold-${property.id}`;
    try {
      await setStatus(property, "sold");
      dropDoubt(doubt);
      toast.success(`Situação alterada para ${statuses.sold.label}.`);
      shownTitle()?.focus();
    } catch (error) {
      if (saidDoubt(error, doubt, "o imóvel foi marcado como vendido", "confira a situação dele antes de repetir")) return;
      const stale = error instanceof ApiError && error.status === 409;
      if (stale) await reload(property.id).catch(() => {});
      if (error instanceof Error) toast.error(stale ? changeNotSaved : failureText(error));
    } finally {
      setSaving(false);
    }
  }

  return (
    <Deals propertyId={property.id}>
      {({ closed }) =>
        closed > 0 && (
          <Alert role="note">
            <Info aria-hidden />
            <AlertDescription className="space-y-3 text-foreground">
              <p>
                Este imóvel tem um negócio fechado.
                {hasRent(property.purpose) && " Se foi uma venda, marque como vendido."}
              </p>
              <Button
                variant="outline"
                className="h-11 aria-disabled:opacity-50 md:h-9"
                aria-disabled={saving}
                onClick={() => void markSold()}
              >
                {saving ? "Salvando…" : "Marcar como vendido"}
              </Button>
            </AlertDescription>
          </Alert>
        )
      }
    </Deals>
  );
}
