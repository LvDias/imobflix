"use client";

import { Info } from "lucide-react";
import { useState } from "react";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useOwnersToInclude } from "@/features/customers/shared/api/use-owners-to-include";
import { OwnerChoice } from "@/features/customers/shared/components/owner-choice";
import type { Deal, Parties } from "../api/use-closing";

// It warns and does not block: the broker may be on the side of the buyer.
export function OwnerNotice({
  deal: { linked_property: linked, parties },
  onParties,
  onIncluded,
}: {
  deal: Deal;
  onParties: (parties: Parties) => Promise<boolean>;
  onIncluded: () => void;
}) {
  const { data: owners } = useOwnersToInclude(linked && !linked.is_removed ? linked.id : undefined);
  const [choice, setChoice] = useState<string[]>();
  const [problem, setProblem] = useState<string>();
  const [including, setIncluding] = useState(false);

  async function include(ids: string[]) {
    if (including) return;
    setIncluding(true);
    const current = parties.map(({ contact_id, role }) => ({ contact_id, role }));
    const included = await onParties([...current, ...ids.map((contact_id) => ({ contact_id, role: "seller" as const }))]);
    setIncluding(false);
    if (included) onIncluded();
  }

  function press() {
    if (choice?.length === 0) setProblem("Escolha quem incluir.");
    else if (choice) void include(choice);
    else if (owners?.length === 1) void include(owners.map(({ contact_id }) => contact_id));
    else setChoice([]);
  }

  const lacksOwner = linked?.lacks_owner_in_deal;
  const hasNoOwner = !lacksOwner && owners?.length === 0;
  return (
    <div role="status" className="empty:sr-only">
      {linked && lacksOwner && (
        <Alert role="presentation">
          <Info aria-hidden />
          <AlertDescription className="space-y-3 text-foreground">
            <p>
              <strong className="font-semibold">O proprietário do imóvel não está neste negócio.</strong> Se a venda é
              dele, inclua antes de fechar: depois, os participantes ficam bloqueados.
            </p>
            {choice && (
              <OwnerChoice
                parties={parties}
                propertyId={linked.id}
                legend="Quem entra como vendedor"
                value={choice}
                onChange={(ids) => {
                  setProblem(undefined);
                  setChoice(ids);
                }}
                error={problem}
              />
            )}
            {owners && owners.length > 0 && (
              <Button
                variant="outline"
                type="button"
                className="h-11 aria-disabled:opacity-50 md:h-9"
                aria-disabled={including}
                onClick={press}
              >
                {including ? "Incluindo…" : "Incluir proprietário"}
              </Button>
            )}
          </AlertDescription>
        </Alert>
      )}
      {linked && hasNoOwner && (
        <Alert role="presentation">
          <Info aria-hidden />
          <AlertDescription className="text-foreground">O imóvel não tem proprietário informado.</AlertDescription>
        </Alert>
      )}
    </div>
  );
}
