"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useContext, useEffect, useId, useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import type { z } from "zod";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, SheetPage } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Textarea } from "@/components/ui/textarea";
import { lossReasonsOf } from "@/features/customers/shared/components/history-text";
import { confirmsLeaving, isLeavingRefusal, leavingKey, LeavingWarning, useLeavingChanges } from "@/features/customers/shared/components/hold";
import { deliveredText, departureText } from "@/features/customers/shared/components/hold-texts";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { afterSending, sayParticipantChanged, useLostParticipants } from "@/features/customers/shared/api/use-lost-participants";
import { useRefusal } from "@/components/shared/use-refused-record";
import { useClosingWrites, useDealToEnd } from "../api/use-closing";
import { useReadOnReturn } from "../api/use-read-on-return";
import { useRefusedDeal } from "../api/use-refused-deal";
import { lossSchema } from "../schemas/closing";
import type { EndingFormProps } from "./ending-sheet";
import { ChangedOnReturn, changedOnReturn, UnreadOnReturn } from "./unread-on-return";
import { changedElsewhere, hasEnded, useEnding } from "./use-ending";

export function LoseForm({ deal, onFinished, onReload, onUnsure }: EndingFormProps) {
  const { lose } = useClosingWrites(deal.id);
  const warningId = useId();
  // A card says only until when it is held. What leaves is read before the button works.
  const isHeld = Boolean("customer" in deal ? deal.held_until : deal.hold);
  // Without a hold the page behind may read the same deal: what it reads must not change what is sent from here.
  const [wasRefused, setWasRefused] = useState(false);
  const [mustRead, setMustRead] = useState(false);
  const reads = isHeld || wasRefused;
  const query = useDealToEnd(deal.id, reads);
  const loaded = reads ? query.data : undefined;
  // The version that the person saw. A reading with the sheet in sight does not change it: the API answers 409.
  const version = useRef<number>(undefined);
  useEffect(() => {
    if (loaded) version.current ??= loaded.version;
  }, [loaded]);
  const page = useContext(SheetPage);
  useLostParticipants(loaded, query.dataUpdatedAt, () => {
    afterSending(page, (loss) => {
      sayParticipantChanged(deal.id, loss);
      onFinished();
    });
  });
  useRefusedDeal(deal.id, Boolean(useRefusal(deal.id, query)) && reads, onFinished);
  const hold = loaded?.hold;
  const held = loaded && hold ? { ...loaded, hold } : undefined;
  const leaving = held && departureText(held, "na hora");
  const rootRef = useRef<HTMLFormElement>(null);
  const { failure, unconfirmed, attempt, finish, isFinished } = useEnding({ dealId: deal.id, undone: "O negócio não foi marcado como perdido", rootRef, onFinished, onUnsure });
  const form = useForm<z.input<typeof lossSchema>, unknown, z.output<typeof lossSchema>>({
    resolver: zodResolver(lossSchema),
    defaultValues: { reason: "", text: "" },
  });
  const { control, formState, register } = form;
  const { errors, isDirty, isSubmitting } = formState;
  const isSending = isSubmitting || isFinished;
  const { forget, say, shown } = useLeavingChanges(loaded && leavingKey(hold), isSending);
  const { isFresh, change } = useReadOnReturn(loaded, query.dataUpdatedAt, isSending, (now, before) => {
    if (hasEnded(now)) return void onReload();
    if (now.version === version.current) return;
    version.current = now.version;
    // When what leaves changed too, its own warning takes the focus.
    return { text: changedOnReturn, takesFocus: leavingKey(now.hold) === leavingKey(before.hold) };
  });
  const isUnknown = reads && (!loaded || mustRead);
  const isUnread = isUnknown || (reads && !isFresh);
  const checking = isUnread && query.isFetching;
  const reasons = Object.entries(lossReasonsOf(deal)).map(([value, label]) => ({ value, label }));
  const reason = useWatch({ control, name: "reason" });

  async function readAgain(refused = wasRefused) {
    const { data, isSuccess } = await query.refetch();
    if (!isSuccess || !refused) return;
    version.current = data.version;
    setMustRead(false);
    say();
  }

  function retry() {
    rootRef.current?.querySelector<HTMLElement>("[type=submit]")?.focus();
    void readAgain();
  }

  const submit = () => form.handleSubmit(async ({ reason, text }) => {
    if (!reason || checking) return;
    if (isUnread) return void readAgain();
    forget();
    let isRefused = false;
    const saved = await attempt(
      () =>
        lose({
          version: (reads ? version.current : undefined) ?? deal.version,
          reason,
          ...(reason === "other" && { text }),
          ...confirmsLeaving(hold),
        }),
      (error) => {
        isRefused = isLeavingRefusal(error);
        return isRefused || showFieldFailure(form, error);
      },
      hold,
      "o negócio foi marcado como perdido",
    );
    if (isRefused) {
      setWasRefused(true);
      setMustRead(true);
      await readAgain(true);
    }
    if (saved) {
      await finish(held ? deliveredText("Negócio marcado como perdido", held) : "Negócio marcado como perdido.", {
        hasLeft: hold?.deal_leaves,
        hold,
      });
    }
  })();

  return (
    <form
      ref={rootRef}
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        void submit();
      }}
    >
      {failure && <SaveFailure error={failure} staleText={changedElsewhere} unconfirmed={unconfirmed} onReload={onReload} />}
      <ChangedOnReturn change={change} />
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
      {isUnread && !isUnknown && <UnreadOnReturn query={query} onRetry={retry} />}
      {isUnknown && query.isError && (
        <LoadFailure retrying={query.isFetching} onRetry={retry}>
          Não foi possível ver o que sai da imobiliária.
        </LoadFailure>
      )}
      <LeavingWarning id={warningId} shown={shown}>
        {leaving && (
          <>
            <strong className="font-semibold">Ao marcar como perdido, {leaving.what}</strong> {leaving.rest}
          </>
        )}
      </LeavingWarning>
      {!isUnknown && !hold?.deal_leaves && (
        <p className="text-sm text-muted-foreground">
          O negócio sai das etapas abertas. Você pode voltar com ele quando quiser.
        </p>
      )}
      <FormSheetFooter
        dirty={isDirty}
        destructive={Boolean(leaving)}
        describedBy={leaving && warningId}
        pending={isSending || checking}
        isChecking={checking && !isSending}
        pendingLabel={checking ? "Verificando…" : undefined}
      >
        Marcar como perdido
      </FormSheetFooter>
    </form>
  );
}
