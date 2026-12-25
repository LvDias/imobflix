"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { DateField } from "@/components/shared/date-field";
import { maybeDone, sendAgain } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { maybeRegistered } from "@/components/shared/messages";
import { formatMoney, parseMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { RadioField } from "@/components/shared/radio-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { useActionId } from "@/components/shared/use-action-id";
import { Textarea } from "@/components/ui/textarea";
import { activitySchema, recordKindLabels, recordKinds, type RecordKind } from "../schemas/activity";
import { localDateTime, toInstant } from "./dates";
import { timeInput } from "./time-value";

export type ActivityRecord = {
  kind: RecordKind;
  occurred_at: string;
  text?: string | null;
  amount_cents?: number | null;
};
// `actionId` repeats when the same form sends the same content again: a registration then answers the first record.
export type SaveActivity = (activity: Required<ActivityRecord>, actionId: string) => Promise<unknown>;

const kindOptions = recordKinds.map((value) => ({ value, label: recordKindLabels[value] }));
const apiFields: Record<string, "date" | "amount"> = { occurred_at: "date", amount_cents: "amount" };

export function ActivitySheet({
  open,
  onOpenChange,
  ...sheet
}: Omit<React.ComponentProps<typeof FormSheet>, "title" | "children"> & {
  saved?: ActivityRecord;
  onSave: SaveActivity;
  onReload?: () => Promise<unknown>;
  // Says that it was saved, in place of the plain notice.
  onSaved?: (said: string) => void;
}) {
  const { saved, onSave, onReload, onSaved, ...props } = sheet;
  const changes = useRef(0);
  const change = (next: boolean) => {
    changes.current += 1;
    onOpenChange(next);
  };
  return (
    <FormSheet
      {...props}
      title={saved ? "Editar registro" : "Registrar contato"}
      open={open}
      onOpenChange={change}
    >
      <ActivityForm
        saved={saved}
        onSave={async (...activity) => {
          const asked = changes.current;
          await onSave(...activity);
          return () => changes.current === asked && change(false);
        }}
        onReload={onReload}
        onSaved={onSaved}
      />
    </FormSheet>
  );
}

function ActivityForm({
  saved,
  onSave,
  onReload,
  onSaved = (said) => toast.success(said),
}: {
  saved?: ActivityRecord;
  onSave: (...activity: Parameters<SaveActivity>) => Promise<() => void>;
  onReload?: () => Promise<unknown>;
  onSaved?: (said: string) => void;
}) {
  const [start] = useState(() => localDateTime(saved?.occurred_at));
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure(saved ? undefined : maybeRegistered);
  const actionId = useActionId();
  const form = useForm({
    resolver: zodResolver(activitySchema),
    defaultValues: {
      kind: saved?.kind ?? "call",
      ...start,
      amount: typeof saved?.amount_cents === "number" ? formatMoney(saved.amount_cents) : "",
      text: saved?.text ?? "",
    },
  });
  const { control, formState, register } = form;
  const { errors, isDirty, isSubmitting } = formState;
  const kind = useWatch({ control, name: "kind" });

  const submit = form.handleSubmit(async ({ kind, date, time, amount, text }) => {
    setFailure(undefined);
    const sameMoment = saved && date === start.date && time === start.time;
    const activity = {
      kind,
      occurred_at: sameMoment ? saved.occurred_at : toInstant(date, time),
      amount_cents: kind === "proposal" ? (parseMoney(amount) ?? null) : null,
      text: text || null,
    };
    let close;
    try {
      close = await onSave(activity, actionId(activity));
    } catch (error) {
      if (!saidLate(error) && !showFieldFailure(form, error, apiFields) && error instanceof Error) setFailure(error);
      return;
    }
    onSaved("Registro salvo.");
    close();
  });

  return (
    <form noValidate className="space-y-6" onSubmit={submit}>
      {failure && (
        <SaveFailure
          error={failure}
          unconfirmed={saved ? undefined : maybeDone(failure, "foi salvo", sendAgain("Salvar", "não vai repetir"))}
          onReload={onReload}
        />
      )}
      <Controller
        control={control}
        name="kind"
        render={({ field: { onChange, ...field } }) => (
          <RadioField {...field} legend="O que aconteceu?" options={kindOptions} onValueChange={onChange} className="gap-0" />
        )}
      />
      <Controller
        control={control}
        name="time"
        render={({ field: time }) => (
          <Controller
            control={control}
            name="date"
            render={({ field: date }) => (
              <DateField
                {...date}
                label="Data"
                error={errors.date?.message}
                time={{ label: "Horário", error: errors.time?.message, ref: time.ref, ...timeInput(time.value, time.onChange) }}
              />
            )}
          />
        )}
      />
      {kind === "proposal" && (
        <FormField label="Valor da proposta em reais (opcional)" error={errors.amount?.message}>
          {(field) => <MoneyField {...field} {...register("amount")} />}
        </FormField>
      )}
      <FormField label={kind === "note" ? "Detalhes" : "Detalhes (opcional)"} error={errors.text?.message}>
        {(field) => <Textarea {...field} {...register("text")} />}
      </FormField>
      <FormSheetFooter dirty={isDirty} pending={isSubmitting} />
    </form>
  );
}
