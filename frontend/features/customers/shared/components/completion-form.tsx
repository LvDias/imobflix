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
import type { components } from "@/lib/api/schema";
import { recordKindLabels } from "../schemas/activity";
import { completionSchema, resultKinds, visitResultSchema } from "../schemas/follow-up";
import { GoneAlert, isChanged, isGone } from "./is-gone";

type CompletionValues = z.input<typeof completionSchema>;
type VisitOutcome = components["schemas"]["VisitOutcomeDto"];
export type FollowUpResult = { kind?: CompletionValues["kind"]; text?: string; visit_outcome?: VisitOutcome };

const kindOptions = resultKinds.map((value) => ({ value, label: recordKindLabels[value] }));

const outcomeOptions: { value: VisitOutcome; label: string }[] = [
  { value: "happened", label: "Aconteceu" },
  { value: "missed", label: "Não aconteceu" },
  { value: "cancelled", label: "Foi cancelada" },
];

export function CompletionForm({
  visitOn,
  cancels = false,
  onComplete,
  onCompleted,
  onKept,
  onGone,
}: {
  // The day of a visit: without it, a plain follow-up.
  visitOn?: string;
  // Starts with the visit as cancelled.
  cancels?: boolean;
  onComplete: (result: FollowUpResult | null) => Promise<unknown>;
  onCompleted: (another: boolean) => void;
  // It is gone, and the sheet stays with what was typed.
  onKept: () => Promise<unknown>;
  // `opensNext`: an earlier try may have completed it, and the person asked for the next one.
  onGone: (error: unknown, opensNext: boolean) => Promise<void>;
}) {
  const [failure, setFailure] = useState<Error>();
  const [gone, setGone] = useState<unknown>();
  const [mayBeDone, setMayBeDone] = useState(false);
  const isVisit = visitOn !== undefined;
  const what = isVisit ? "o resultado da visita foi salvo" : "o follow-up foi concluído";
  const saidLate = useLateFailure(`Não deu para confirmar se ${what}. Confira na lista antes de repetir.`);
  const form = useForm<CompletionValues>({
    resolver: zodResolver(visitOn === undefined ? completionSchema : visitResultSchema(visitOn)),
    defaultValues: { text: "", kind: "note", visit_outcome: cancels ? "cancelled" : "", another: false },
  });
  const { control, formState, register } = form;
  const typed = useWatch({ control, name: "text" }).trim() !== "";

  const submit = form.handleSubmit(async ({ text, kind, visit_outcome, another }) => {
    setFailure(undefined);
    setGone(undefined);
    try {
      const outcome = outcomeOptions.find(({ value }) => value === visit_outcome)?.value;
      if (isVisit) await onComplete({ visit_outcome: outcome, ...(text && { text }) });
      else await onComplete(text ? { kind, text } : null);
    } catch (error) {
      if (error instanceof Error && isUnconfirmed(error)) setMayBeDone(true);
      if (isChanged(error)) void onKept();
      // An earlier try that may have completed it may have saved the text too.
      if (isGone(error) && text && !mayBeDone) {
        void onKept();
        if (!saidLate(error)) setGone(error);
      } else if (isGone(error)) await onGone(error, another && mayBeDone);
      else if (!saidLate(error) && !showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    onCompleted(another);
  });

  return (
    <form noValidate className="space-y-6" onSubmit={submit}>
      {gone !== undefined && <GoneAlert error={gone} />}
      {failure && (
        <SaveFailure
          error={failure}
          unconfirmed={maybeDone(failure, what, sendAgain(isVisit ? "Salvar resultado" : "Concluir", "não vai repetir"))}
        />
      )}
      {isVisit && (
        <Controller
          control={control}
          name="visit_outcome"
          render={({ field: { onChange, ...field } }) => (
            <RadioField
              {...field}
              legend="O que aconteceu?"
              options={outcomeOptions}
              onValueChange={onChange}
              error={formState.errors.visit_outcome?.message}
              className="gap-0"
            />
          )}
        />
      )}
      <FormField
        label={isVisit ? "Conte em poucas palavras (opcional)" : "Como foi? (opcional)"}
        error={formState.errors.text?.message}
      >
        {/* The button that opened this step went away with the focus. */}
        {(field) => <Textarea {...field} {...register("text")} autoFocus={cancels} />}
      </FormField>
      {typed && !isVisit && (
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
      <FormSheetFooter dirty={formState.isDirty} pending={formState.isSubmitting} pendingLabel={isVisit ? "Salvando…" : "Concluindo…"}>
        {isVisit ? "Salvar resultado" : "Concluir"}
      </FormSheetFooter>
    </form>
  );
}
