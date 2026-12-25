"use client";

import { Info } from "lucide-react";
import { useRef, useState } from "react";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  askCaptorOfOwner,
  canEnterDeal,
  ownerIsOut,
  useLinkedOwners,
  whyNobodyEnters,
} from "@/features/customers/shared/api/use-linked-owners";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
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
  const isUnseen = linked?.lacks_owner_in_deal === null && !linked.is_removed;
  const query = useLinkedOwners(linked && !linked.is_removed && !isUnseen ? linked.id : undefined);
  const owners = query.data?.filter(canEnterDeal);
  const onlyOwner = owners?.length === 1 ? owners[0] : undefined;
  const includeRef = useRef<HTMLButtonElement>(null);
  const textRef = useRef<HTMLParagraphElement>(null);
  const afterRedraw = useAfterRedraw();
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
    else if (onlyOwner) void include([onlyOwner.contact_id]);
    else setChoice([]);
  }

  async function retry() {
    const { data } = await query.refetch();
    if (data) afterRedraw(() => (includeRef.current ?? textRef.current)?.focus());
  }

  const lacksOwner = linked?.lacks_owner_in_deal;
  const hasNoOwner = !lacksOwner && query.data?.length === 0;
  return (
    <div role="status" className="empty:sr-only">
      {linked && lacksOwner && (
        <Alert role="presentation">
          <Info aria-hidden />
          <AlertDescription className="space-y-3 text-foreground">
            <p ref={textRef} tabIndex={-1}>
              <strong className="font-semibold wrap-anywhere">
                {onlyOwner
                  ? `${onlyOwner.name}, proprietário do imóvel, não está neste negócio.`
                  : ownerIsOut}
              </strong>{" "}
              {query.data && owners?.length === 0
                ? whyNobodyEnters(query.data)
                : "Se a venda é dele, inclua antes de fechar: depois, os participantes ficam bloqueados."}
            </p>
            {!owners && query.isError && (
              <LoadFailure retrying={query.isFetching} onRetry={() => void retry()}>
                Não foi possível carregar os proprietários.
              </LoadFailure>
            )}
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
                ref={includeRef}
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
      {isUnseen && (
        <Alert role="presentation">
          <Info aria-hidden />
          <AlertDescription className="text-foreground">{askCaptorOfOwner}</AlertDescription>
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
