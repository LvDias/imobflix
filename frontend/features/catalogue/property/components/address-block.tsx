"use client";

import { CircleCheck, Clock } from "lucide-react";
import { useId, useRef, useState } from "react";
import { toast } from "sonner";
import { failureText, isStale, maybeDone } from "@/components/shared/failure-text";
import { FieldProblem } from "@/components/shared/field-problem";
import { FormSheet, isUnconfirmed } from "@/components/shared/form-sheet";
import { WhatsappLink } from "@/components/shared/whatsapp-link";
import { Button } from "@/components/ui/button";
import { useCatalogueAccess } from "../../shared/api/use-catalogue";
import { useRequestWrites, type Offer } from "../api/use-offer";
import { requestState } from "../request-state";
import { AskForm } from "./ask-form";
import { ReleasedAddress } from "./released-address";

const icons = { open: Clock, released: CircleCheck };

function withdrawFailure(error: Error) {
  if (isStale(error)) return "Este pedido mudou antes de você retirar.";
  if (isUnconfirmed(error)) return maybeDone(error, "o pedido foi retirado", "confira antes de repetir");
  return failureText(error);
}

export function AddressBlock({ offer }: { offer: Offer }) {
  const id = useId();
  const { canWrite } = useCatalogueAccess();
  const { reread, withdraw } = useRequestWrites(offer.id);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const askRef = useRef<HTMLButtonElement>(null);
  const [isAsking, setAsking] = useState(false);
  const { captor, is_mine, is_reserved, request } = offer;
  const { canAsk, kind, text } = requestState(offer);
  const Icon = kind === "open" || kind === "released" ? icons[kind] : undefined;
  const isRefusedNow = canAsk && is_reserved;

  async function takeBack() {
    if (!request || withdraw.isPending) return;
    try {
      await withdraw.mutateAsync(request);
    } catch {
      return;
    }
    toast.success("Pedido retirado.");
    headingRef.current?.focus();
  }

  function ask() {
    withdraw.reset();
    setAsking(true);
  }

  function actions() {
    if (!canWrite) return <p className="text-sm">Só o titular ou um administrador da sua conta pede o endereço.</p>;
    if (request && kind === "open") {
      return (
        <Button
          variant="outline"
          className="h-11 aria-disabled:opacity-50 md:h-9"
          aria-disabled={withdraw.isPending}
          onClick={() => void takeBack()}
        >
          {withdraw.isPending ? "Retirando…" : "Retirar pedido"}
        </Button>
      );
    }
    if (request && kind === "released") {
      return (
        <>
          <ReleasedAddress key={request.id} requestId={request.id} onRefused={reread} />
          {request.captor_whatsapp && (
            <WhatsappLink
              variant="outline"
              className="h-auto min-h-11 whitespace-normal md:min-h-9"
              phone={request.captor_whatsapp}
              label={`Falar com ${captor.professional_name}`}
            />
          )}
        </>
      );
    }
    if (!canAsk || is_reserved) return null;
    return (
      <Button ref={askRef} className="h-11 md:h-9" onClick={ask}>
        {kind === "none" ? "Pedir endereço" : "Pedir de novo"}
      </Button>
    );
  }

  return (
    <section aria-labelledby={id} className="space-y-3 rounded-xl border p-4">
      <h2 id={id} ref={headingRef} tabIndex={-1} className="scroll-mt-24 font-semibold">
        Endereço completo
      </h2>
      {is_mine ? (
        <p className="text-sm">Outros corretores precisam pedir o endereço a você.</p>
      ) : (
        <>
          <div role="status" className="space-y-1 text-sm wrap-anywhere">
            {!(isRefusedNow && kind === "none") && (
              <p className="flex items-start gap-2">
                {Icon && <Icon className="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden />}
                <span>{text}</span>
              </p>
            )}
            {isRefusedNow && <p>Imóvel reservado: não recebe pedidos agora.</p>}
          </div>
          {actions()}
          {withdraw.error && <FieldProblem>{withdrawFailure(withdraw.error)}</FieldProblem>}
          <FormSheet
            title="Pedir endereço"
            open={isAsking && canWrite}
            onOpenChange={setAsking}
            returnsToChoice
            onCloseAutoFocus={(event) => {
              event.preventDefault();
              // Gone when the request was sent.
              (askRef.current ?? headingRef.current)?.focus();
            }}
          >
            <AskForm offer={offer} onSent={() => setAsking(false)} />
          </FormSheet>
        </>
      )}
    </section>
  );
}
