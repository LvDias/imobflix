"use client";

import { useState } from "react";
import { toast } from "sonner";
import { focusOnMount, maybeDone, sendAgain } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import { RadioField } from "@/components/shared/radio-field";
import { SaveFailure } from "@/components/shared/save-failure";
import { useActionId } from "@/components/shared/use-action-id";
import { ApiError } from "@/lib/api/client";
import { useParticipation } from "../../shared/api/use-catalogue";
import { isDailyLimit, reasonLabels } from "../../shared/text";
import { useRequestWrites, type Offer, type Reason } from "../api/use-offer";

const reasons = (Object.keys(reasonLabels) as Reason[]).map((value) => ({ value, label: reasonLabels[value] }));

export function AskForm({ offer, onSent }: { offer: Offer; onSent: () => void }) {
  const { ask } = useRequestWrites(offer.id);
  const actionId = useActionId();
  const whatsapp = useParticipation().data?.partner_whatsapp;
  const [reason, setReason] = useState<Reason>();
  const [isMissing, setMissing] = useState(false);
  const [failure, setFailure] = useState<Error>();
  const sayLateFailure = useLateFailure("Não deu para confirmar se o pedido foi enviado. Confira na página do imóvel.");

  async function send(form: HTMLFormElement) {
    if (ask.isPending) return;
    setFailure(undefined);
    if (!reason) {
      setMissing(true);
      form.querySelector<HTMLElement>("[role=radio]")?.focus();
      return;
    }
    try {
      await ask.mutateAsync({ reason, action_id: actionId({ offer: offer.id, reason }) });
    } catch (error) {
      // Gone from the catalogue: the page itself says so.
      const isGone = error instanceof ApiError && error.status === 404;
      if (error instanceof Error && (isGone || !sayLateFailure(error))) setFailure(error);
      return;
    }
    toast.success("Pedido enviado.");
    onSent();
  }

  return (
    <form
      noValidate
      onSubmit={(event) => {
        event.preventDefault();
        void send(event.currentTarget);
      }}
      className="space-y-6"
    >
      {failure &&
        (isDailyLimit(failure) ? (
          <div ref={focusOnMount} tabIndex={-1}>
            <FormAlert>Você já fez 10 pedidos hoje. Tente amanhã.</FormAlert>
          </div>
        ) : (
          <SaveFailure
            error={failure}
            unconfirmed={maybeDone(failure, "o pedido foi enviado", sendAgain("Enviar pedido", "ele não vai duas vezes"))}
          />
        ))}
      <p className="text-sm wrap-anywhere">
        {offer.captor.professional_name} vai ver o seu nome, o seu CRECI, o seu WhatsApp para parceiros
        {whatsapp && `, ${formatInternationalPhone(whatsapp)}`}, e o motivo.
      </p>
      <RadioField
        legend="Por que você precisa?"
        options={reasons}
        value={reason ?? ""}
        onValueChange={(value) => {
          setReason(reasons.find((option) => option.value === value)?.value);
          setMissing(false);
        }}
        error={isMissing ? "Escolha um motivo." : undefined}
      />
      <p className="text-sm text-muted-foreground">
        Não mande dados do cliente: combine a visita direto com quem captou.
      </p>
      {/* A choice alone is nothing to lose: closing does not ask. */}
      <FormSheetFooter dirty={false} pending={ask.isPending} pendingLabel="Enviando…">
        Enviar pedido
      </FormSheetFooter>
    </form>
  );
}
