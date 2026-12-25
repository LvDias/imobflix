"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import type { z } from "zod";
import { maybeDone, sendAgain } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, isUnconfirmed, useLateFailure } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { recordKindLabels } from "../schemas/activity";
import { completionSchema, resultKinds } from "../schemas/follow-up";
import { isGone } from "./is-gone";

type CompletionValues = z.input<typeof completionSchema>;
export type FollowUpResult = Pick<CompletionValues, "kind" | "text">;

const kindOptions = resultKinds.map((value) => ({ value, label: recordKindLabels[value] }));

export function CompletionForm({
  onComplete,
  onCompleted,
  onGone,
}: {
  onComplete: (result: FollowUpResult | null) => Promise<unknown>;
  onCompleted: (another: boolean) => void;
  // `opensNext`: an earlier try may have completed it, and the person asked for the next one.
  onGone: (error: unknown, opensNext: boolean) => Promise<void>;
}) {
  const [failure, setFailure] = useState<Error>();
  const [mayBeDone, setMayBeDone] = useState(false);
  const saidLate = useLateFailure("Não deu para confirmar se o follow-up foi concluído. Confira na lista antes de repetir.");
  const form = useForm<CompletionValues>({
    resolver: zodResolver(completionSchema),
    defaultValues: { text: "", kind: "note", another: false },
  });
  const { control, formState, register } = form;
  const typed = useWatch({ control, name: "text" }).trim() !== "";

  const submit = form.handleSubmit(async ({ text, kind, another }) => {
    setFailure(undefined);
    try {
      await onComplete(text ? { kind, text } : null);
    } catch (error) {
      if (error instanceof Error && isUnconfirmed(error)) setMayBeDone(true);
      if (isGone(error)) await onGone(error, another && mayBeDone);
      else if (!saidLate(error) && !showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    onCompleted(another);
  });

  return (
    <form noValidate className="space-y-6" onSubmit={submit}>
      {failure && (
        <SaveFailure
          error={failure}
          unconfirmed={maybeDone(failure, "o follow-up foi concluído", sendAgain("Concluir", "não vai repetir"))}
        />
      )}
      <FormField label="Como foi? (opcional)" error={formState.errors.text?.message}>
        {(field) => <Textarea {...field} {...register("text")} />}
      </FormField>
      {typed && (
        <Controller
          control={control}
          name="kind"
          render={({ field: { onChange, ...field } }) => (
            <RadioField {...field} legend="Registrar como" options={kindOptions} onValueChange={onChange} className="gap-0" />
          )}
        />
      )}
      <Controller
        control={control}
        name="another"
        render={({ field: { value, onChange, ...field } }) => (
          <Label className="min-h-11 font-normal">
            <Checkbox {...field} checked={value} onCheckedChange={onChange} />
            Criar o próximo follow-up
          </Label>
        )}
      />
      <FormSheetFooter dirty={formState.isDirty} pending={formState.isSubmitting} pendingLabel="Concluindo…">
        Concluir
      </FormSheetFooter>
    </form>
  );
}
