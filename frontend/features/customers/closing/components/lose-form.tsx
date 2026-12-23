"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import type { z } from "zod";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Textarea } from "@/components/ui/textarea";
import { lossReasonLabels } from "@/features/customers/shared/components/history-text";
import { useClosingWrites } from "../api/use-closing";
import { lossSchema } from "../schemas/closing";
import type { EndingFormProps } from "./ending-sheet";
import { changedByOthers, useEnding } from "./use-ending";

const reasons = Object.entries(lossReasonLabels).map(([value, label]) => ({ value, label }));

export function LoseForm({ deal, onFinished, onReload }: EndingFormProps) {
  const { lose } = useClosingWrites(deal.id);
  const rootRef = useRef<HTMLFormElement>(null);
  const { failure, attempt, finish } = useEnding({ dealId: deal.id, undone: "O negócio não foi marcado como perdido", rootRef, onFinished });
  const form = useForm<z.input<typeof lossSchema>, unknown, z.output<typeof lossSchema>>({
    resolver: zodResolver(lossSchema),
    defaultValues: { reason: "", text: "" },
  });
  const { control, formState, register } = form;
  const { errors, isDirty, isSubmitting } = formState;
  const reason = useWatch({ control, name: "reason" });

  const submit = form.handleSubmit(async ({ reason, text }) => {
    if (!reason) return;
    const saved = await attempt(
      () => lose({ version: deal.version, reason, ...(reason === "other" && { text }) }),
      (error) => showFieldFailure(form, error),
    );
    if (saved) await finish("Negócio marcado como perdido.");
  });

  return (
    <form ref={rootRef} noValidate className="space-y-6" onSubmit={submit}>
      {failure && <SaveFailure error={failure} staleText={changedByOthers} onReload={onReload} />}
      <Controller
        control={control}
        name="reason"
        render={({ field: { onChange, ...field } }) => (
          <RadioField
            {...field}
            legend="Por que não deu certo?"
            options={reasons}
            onValueChange={onChange}
            error={errors.reason?.message}
            className="gap-0"
          />
        )}
      />
      {reason === "other" && (
        <FormField label="Conte o que aconteceu" error={errors.text?.message}>
          {(field) => <Textarea {...field} {...register("text")} />}
        </FormField>
      )}
      <p className="text-sm text-muted-foreground">
        O negócio sai das etapas abertas. Você pode voltar com ele quando quiser.
      </p>
      <FormSheetFooter dirty={isDirty} pending={isSubmitting}>
        Marcar como perdido
      </FormSheetFooter>
    </form>
  );
}
