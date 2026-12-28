"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useRef } from "react";
import { useForm } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter } from "@/components/shared/form-sheet";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { Textarea } from "@/components/ui/textarea";
import { useStages } from "@/features/customers/shared/api/use-stages";
import { formatDay } from "@/features/customers/shared/components/dates";
import { isRental } from "@/features/customers/shared/components/history-text";
import { hasMainLeft } from "@/features/customers/shared/components/restricted-data";
import { isOpenStage, reopeningForbidden } from "@/features/customers/shared/components/stage-rules";
import { useCurrentUser } from "@/lib/session";
import { useClosingWrites } from "../api/use-closing";
import { reopeningSchema } from "../schemas/closing";
import type { EndingFormProps } from "./ending-sheet";
import { changedElsewhere, useEnding } from "./use-ending";

export function ReopenForm({ deal, stage, onFinished, onReload, onUnsure }: EndingFormProps) {
  const { data: stages = [stage] } = useStages();
  const { reopen } = useClosingWrites(deal.id);
  const { data: user } = useCurrentUser();
  const seesFinances = !isRental(deal) && user?.workspace?.permissions.includes("finance:access");
  const rootRef = useRef<HTMLFormElement>(null);
  const warningId = useId();
  // The card of the board does not say who left.
  const mainLeft = "parties" in deal && hasMainLeft(deal.parties);
  const { failure, unconfirmed, attempt, finish, isFinished } = useEnding({
    dealId: deal.id,
    forbidden: reopeningForbidden,
    undone: "O negócio não foi reaberto",
    rootRef,
    onFinished,
    onUnsure,
  });
  const form = useForm({
    resolver: zodResolver(reopeningSchema),
    defaultValues: { reason: "", stage_id: stage.id },
  });
  const reopensIn = stages.filter((other) => isOpenStage(other) && isRental(other) === isRental(stage));
  const { formState, register } = form;
  const { errors, isDirty, isSubmitting } = formState;

  const submit = form.handleSubmit(async (values) => {
    const saved = await attempt(
      () => reopen({ ...values, version: deal.version }, deal.closed_on),
      (error) => showFieldFailure(form, error),
      undefined,
      "o negócio foi reaberto",
    );
    if (saved) await finish("Negócio reaberto.");
  });

  return (
    <form ref={rootRef} noValidate className="space-y-6" onSubmit={submit}>
      {failure && <SaveFailure error={failure} staleText={changedElsewhere} unconfirmed={unconfirmed} onReload={onReload} />}
      <FormField label="Motivo" error={errors.reason?.message}>
        {(field) => <Textarea {...field} {...register("reason")} />}
      </FormField>
      <FormField label="Voltar para a etapa" error={errors.stage_id?.message}>
        {(field) => (
          <NativeSelect {...field} {...register("stage_id")}>
            {reopensIn.map(({ id, name }) => (
              <NativeSelectOption key={id} value={id}>
                {name}
              </NativeSelectOption>
            ))}
          </NativeSelect>
        )}
      </FormField>
      {deal.closed_on && (
        <p className="text-sm text-muted-foreground">
          O fechamento de <time dateTime={deal.closed_on}>{formatDay(deal.closed_on)}</time> deixa de valer. Para
          concluir, será preciso fechar de novo. Ao fechar, confira a data: ela pode vir com o dia de hoje.
        </p>
      )}
      {seesFinances && (
        <p className="text-sm">
          Se a comissão já entrou, ela continua no livro. Confira em Comissões antes de confirmar a nova.
        </p>
      )}
      {mainLeft && (
        <p id={warningId} className="text-sm">
          O cliente principal saiu da imobiliária. Depois de reabrir, pode não ser possível fechar este negócio de novo.
        </p>
      )}
      <FormSheetFooter
        dirty={isDirty}
        pending={isSubmitting || isFinished}
        pendingLabel="Reabrindo…"
        describedBy={mainLeft ? warningId : undefined}
      >
        Reabrir negócio
      </FormSheetFooter>
    </form>
  );
}
