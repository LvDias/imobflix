"use client";

import { CircleCheck, Clock } from "lucide-react";
import Link from "next/link";
import { WhatsappLink } from "@/components/shared/whatsapp-link";
import { Button } from "@/components/ui/button";
import { brokerText, reasonLabels } from "../../shared/text";
import { useRequestWrites, type SentRequest } from "../api/use-requests";
import { RequestCard } from "./request-card";
import type { Act } from "./use-request-action";
import { momentOf, sentText, stageOf } from "./words";

export function SentCard({ request, act, isBusy }: { request: SentRequest; act: Act; isBusy: boolean }) {
  const { captor, captor_whatsapp, code, offer_id } = request;
  const { withdraw } = useRequestWrites();
  const stage = stageOf(request);
  const property = offer_id && `/imoveis/catalogo/${offer_id}`;
  const title = captor ? `${code}, de ${brokerText(captor)}` : code;
  const canOpen = stage === "released" && property;
  return (
    <RequestCard
      requestId={request.id}
      isWaiting={false}
      title={property ? <Link href={property} className="text-primary underline">{title}</Link> : title}
      icon={stage === "open" ? Clock : stage === "released" ? CircleCheck : undefined}
      iconClass={stage === "open" ? "text-muted-foreground" : "text-success"}
      situation={sentText(request)}
      actions={
        (stage === "open" || canOpen) && (
          <>
            {stage === "open" && (
              <Button
                variant="outline"
                className="h-11 aria-disabled:opacity-50 md:h-9"
                aria-disabled={isBusy}
                aria-label={`Retirar pedido do ${code}`}
                onClick={() => {
                  if (isBusy) return;
                  void act(request.id, () => withdraw(request), { done: "Pedido retirado.", what: "o pedido foi retirado" });
                }}
              >
                Retirar pedido
              </Button>
            )}
            {canOpen && (
              <Button asChild className="h-11 md:h-9">
                <Link href={canOpen} aria-label={`Ver endereço do ${code}`}>
                  Ver endereço
                </Link>
              </Button>
            )}
            {canOpen && captor && captor_whatsapp && (
              <WhatsappLink
                phone={captor_whatsapp}
                label={`Falar com ${captor.professional_name}`}
                variant="outline"
                className="h-auto min-h-11 whitespace-normal wrap-anywhere md:min-h-9"
              />
            )}
          </>
        )
      }
    >
      <p>{reasonLabels[request.reason]}</p>
      <p className="text-muted-foreground tabular-nums">Você pediu em {momentOf(request.asked_at)}</p>
      {!offer_id && <p>Este imóvel não está no catálogo para você agora.</p>}
    </RequestCard>
  );
}
