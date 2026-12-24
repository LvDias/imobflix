"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import type { z } from "zod";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Textarea } from "@/components/ui/textarea";
import { lossReasonLabels } from "@/features/customers/shared/components/history-text";
import { confirmsLeaving, isLeavingRefusal, LeavingWarning } from "@/features/customers/shared/components/hold";
import { deliveredText, departureText } from "@/features/customers/shared/components/hold-texts";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { useClosingWrites, useDealToEnd } from "../api/use-closing";
import { lossSchema } from "../schemas/closing";
import type { EndingFormProps } from "./ending-sheet";
import { changedByOthers, useEnding } from "./use-ending";

const reasons = Object.entries(lossReasonLabels).map(([value, label]) => ({ value, label }));

export function LoseForm({ deal, onFinished, onReload }: EndingFormProps) {
  const { lose } = useClosingWrites(deal.id);
  const warningId = useId();
  // A card says only until when it is held. What leaves is read before the button works.
  const isHeld = Boolean("customer" in deal ? deal.held_until : deal.hold);
  const query = useDealToEnd(deal.id, isHeld);
  const loaded = query.data;
  const hold = loaded?.hold;
  const held = loaded && hold ? { ...loaded, hold } : undefined;
  const leaving = held && departureText(held, "na hora");
  const [changes, setChanges] = useState(0);
  const checking = query.isFetching && (isHeld ? !loaded || changes > 0 : true);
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
    if (!reason || checking) return;
    if (query.isError || (isHeld && !loaded)) {
      void query.refetch();
      return;
    }
    let isRefused = false;
    const saved = await attempt(
      () =>
        lose({
          version: loaded?.version ?? deal.version,
          reason,
          ...(reason === "other" && { text }),
          ...confirmsLeaving(hold),
        }),
      (error) => {
        isRefused = isLeavingRefusal(error);
        return isRefused || showFieldFailure(form, error);
      },
    );
    if (isRefused) {
      const { isSuccess } = await query.refetch();
      if (isSuccess) setChanges((turn) => turn + 1);
    }
    if (saved) {
      await finish(held ? deliveredText("Negócio marcado como perdido", held) : "Negócio marcado como perdido.", {
        hasLeft: hold?.deal_leaves,
      });
    }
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
      {query.isError && (
        <LoadFailure retrying={query.isFetching} onRetry={() => void query.refetch()}>
          Não foi possível ver o que sai da imobiliária.
        </LoadFailure>
      )}
      <LeavingWarning id={warningId} changes={changes}>
        {leaving && (
          <>
            <strong className="font-semibold">Ao marcar como perdido, {leaving.what}</strong> {leaving.rest}
          </>
        )}
      </LeavingWarning>
      {!(isHeld && !loaded) && !hold?.deal_leaves && (
        <p className="text-sm text-muted-foreground">
          O negócio sai das etapas abertas. Você pode voltar com ele quando quiser.
        </p>
      )}
      <FormSheetFooter
        dirty={isDirty}
        destructive={Boolean(leaving)}
        describedBy={leaving && warningId}
        pending={isSubmitting || checking}
        pendingLabel={checking ? "Verificando…" : undefined}
      >
        Marcar como perdido
      </FormSheetFooter>
    </form>
  );
}
