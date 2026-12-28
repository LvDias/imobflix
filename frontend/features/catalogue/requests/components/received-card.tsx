"use client";

import { CircleAlert, CircleCheck } from "lucide-react";
import Link from "next/link";
import { useState } from "react";
import { formatDay } from "@/components/shared/business-date";
import { ConfirmDialog, useWhenClosed } from "@/components/shared/confirm-dialog";
import { Fold } from "@/components/shared/fold";
import { WhatsappLink } from "@/components/shared/whatsapp-link";
import { Button } from "@/components/ui/button";
import { useRequestWrites, type ReceivedRequest } from "../api/use-requests";
import { RequestCard } from "./request-card";
import type { Act } from "./use-request-action";
import { momentOf, receivedReasons, receivedText, stageOf } from "./words";

type Props = {
  request: ReceivedRequest;
  act: Act;
  isBusy: boolean;
  onRelease: (opener: HTMLElement) => void;
  headingRef: React.RefObject<HTMLElement | null>;
};

const buttonClass = "h-11 aria-disabled:opacity-50 md:h-9";

export function ReceivedCard({ request, act, isBusy, onRelease, headingRef }: Props) {
  const { answered_by, asker_creci, asker_name, asker_whatsapp, code, opened_on, property_id, property_title } = request;
  const { refuse, end } = useRequestWrites();
  const stage = stageOf(request);
  const isLive = stage === "open" || stage === "released";
  const title = [code, property_title].filter(Boolean).join(" · ");
  return (
    <RequestCard
      requestId={request.id}
      isWaiting={stage === "open"}
      title={property_id ? <Link href={`/imoveis/${property_id}`} className="text-primary underline">{title}</Link> : code}
      icon={stage === "open" ? CircleAlert : stage === "released" ? CircleCheck : undefined}
      iconClass={stage === "open" ? "text-warning" : "text-success"}
      situation={receivedText(request)}
      actions={
        isLive && (
          <>
            {stage === "open" && property_id && (
              <Button
                className={buttonClass}
                aria-disabled={isBusy}
                aria-label={`Liberar endereço do ${code} para ${asker_name}`}
                onClick={(event) => {
                  if (!isBusy) onRelease(event.currentTarget);
                }}
              >
                Liberar endereço
              </Button>
            )}
            {stage === "open" && (
              <Confirmed
                label="Não liberar"
                name={`Não liberar o endereço do ${code} para ${asker_name}`}
                title="Não liberar o endereço?"
                description={`${asker_name} vai ler só que não foi liberado, sem o motivo.`}
                isBusy={isBusy}
                headingRef={headingRef}
                onConfirm={(closed) =>
                  act(request.id, () => refuse(request), {
                    done: "Endereço não liberado.",
                    what: "o pedido foi respondido",
                    closed,
                  })
                }
              />
            )}
            {stage === "released" && (
              <Confirmed
                label="Encerrar acesso"
                name={`Encerrar acesso de ${asker_name} ao ${code}`}
                title="Encerrar o acesso?"
                description={`O endereço para de abrir agora para ${asker_name}.`}
                isBusy={isBusy}
                headingRef={headingRef}
                onConfirm={(closed) =>
                  act(request.id, () => end(request), { done: "Acesso encerrado.", what: "o acesso foi encerrado", closed })
                }
              />
            )}
            {asker_whatsapp && (
              <WhatsappLink
                phone={asker_whatsapp}
                label="Conversar no WhatsApp"
                name={asker_name}
                variant="outline"
                className="h-11 md:h-9"
              />
            )}
          </>
        )
      }
    >
      <p>
        {asker_name} · CRECI-{asker_creci}
      </p>
      <p>{receivedReasons[request.reason]}</p>
      <p className="text-muted-foreground tabular-nums">Pediu em {momentOf(request.asked_at)}</p>
      {request.is_asker_erased && <p>A conta deste corretor foi apagada. O nome e o CRECI continuam neste pedido, como registro.</p>}
      {answered_by && <p className="text-muted-foreground">Respondido por {answered_by}</p>}
      <Openings days={opened_on} isReleased={stage === "released"} about={`do ${code} por ${asker_name}`} />
    </RequestCard>
  );
}

function Openings({ days, isReleased, about }: { days: string[]; isReleased: boolean; about: string }) {
  const [isOpen, setOpen] = useState(false);
  const [first, ...others] = days.toSorted();
  if (!first) return isReleased && <p>Ainda não abriu o endereço</p>;
  if (others.length === 0) return <p>Abriu o endereço em {formatDay(first)}</p>;
  return (
    <Fold
      title="Abriu o endereço"
      about={about}
      summary={`em ${formatDay(first)} e mais ${others.length} ${others.length === 1 ? "dia" : "dias"}`}
      isOpen={isOpen}
      onToggle={() => setOpen(!isOpen)}
    >
      <ul className="tabular-nums">
        {[first, ...others].map((day) => (
          <li key={day}>{formatDay(day)}</li>
        ))}
      </ul>
    </Fold>
  );
}

function Confirmed({
  label,
  name,
  title,
  description,
  isBusy,
  headingRef,
  onConfirm,
}: {
  label: string;
  name: string;
  title: string;
  description: string;
  isBusy: boolean;
  headingRef: Props["headingRef"];
  onConfirm: (closed: Promise<void>) => Promise<void>;
}) {
  const { closed, onClosed } = useWhenClosed();
  return (
    <ConfirmDialog
      trigger={
        <Button variant="outline" className={buttonClass} aria-disabled={isBusy} aria-label={name}>
          {label}
        </Button>
      }
      title={title}
      description={description}
      confirmLabel={label}
      onConfirm={() => void onConfirm(closed())}
      onClosed={onClosed}
      headingRef={headingRef}
    />
  );
}
