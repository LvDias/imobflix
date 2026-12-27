"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { useForm } from "react-hook-form";
import { toast } from "sonner";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, useLateFailure, useRereadAfterDoubt } from "@/components/shared/form-sheet";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Textarea } from "@/components/ui/textarea";
import { ApiError } from "@/lib/api/client";
import { useReferralWrites, type Referral, type Referred } from "../api/use-referral";
import { referralReasonSchema } from "../schemas/referral";

export type ReasonStep = "remove" | "invalidate" | "validate";

export const reasonTitles: Record<ReasonStep, string> = {
  remove: "Remover indicação",
  invalidate: "Marcar como não válida",
  validate: "Voltar a valer",
};

export const ofWhat: Record<Referred["kind"], string> = { contact: "cliente", property: "imóvel" };

const consequences: Record<ReasonStep, (kind: Referred["kind"]) => string> = {
  remove: (kind) => `O histórico do ${ofWhat[kind]} guarda quem removeu e quando, sem o nome de quem indicou.`,
  invalidate: () => "A indicação continua na ficha, com o motivo. Dá para desfazer depois.",
  validate: (kind) =>
    `A situação volta a vir ${kind === "contact" ? "dos negócios do cliente" : "do imóvel"}, e o motivo de não valer é apagado.`,
};

const done: Record<ReasonStep, string> = {
  remove: "Indicação removida.",
  invalidate: "Indicação marcada como não válida.",
  validate: "A indicação voltou a valer.",
};

export function ReferralReasonForm({
  step,
  referred,
  referral,
  onSaved,
  onReload,
}: {
  step: ReasonStep;
  referred: Referred;
  referral: Referral;
  onSaved: () => void;
  onReload: () => Promise<unknown>;
}) {
  const { remove, setValidity, reload } = useReferralWrites(referred);
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure(undefined, { recordId: referred.id });
  const rereadAfter = useRereadAfterDoubt(reload);
  const needsReason = step === "invalidate" || (step === "remove" && !referral.referrer.is_anonymized);
  const form = useForm({
    resolver: needsReason ? zodResolver(referralReasonSchema) : undefined,
    defaultValues: { reason: "" },
  });
  const { errors, isDirty, isSubmitting } = form.formState;

  const submit = form.handleSubmit(async ({ reason }) => {
    const { version } = referral;
    setFailure(undefined);
    try {
      if (step === "remove") await remove({ version, reason });
      else await setValidity({ version, is_valid: step === "validate", reason: reason || null });
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) void reload().catch(() => {});
      rereadAfter(error);
      if (!saidLate(error) && !showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    saidLate.answered();
    toast.success(done[step]);
    onSaved();
  });

  return (
    <form noValidate className="space-y-6" onSubmit={submit}>
      {failure && <SaveFailure error={failure} onReload={onReload} />}
      <p className="text-sm wrap-anywhere">
        Quem indicou: <span className="font-semibold">{referral.referrer.name}</span>
      </p>
      <p className="text-sm">{consequences[step](referred.kind)}</p>
      {needsReason && (
        <FormField label="Motivo" error={errors.reason?.message}>
          {(field) => <Textarea {...field} {...form.register("reason")} />}
        </FormField>
      )}
      <FormSheetFooter dirty={isDirty} pending={isSubmitting} destructive={step === "remove"}>
        {reasonTitles[step]}
      </FormSheetFooter>
    </form>
  );
}
