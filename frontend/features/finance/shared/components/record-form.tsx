"use client";

import { useLayoutEffect, useRef, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useFormState, type FieldErrors, type FieldPath, type FieldValues, type UseFormReturn } from "react-hook-form";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText, focusOnMount, maybeDone } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import {
  FormSheetFooter,
  isUnconfirmed,
  useAfterSuccess,
  useLateDescription,
  useSheetPlace,
  useSheetRefused,
  useUnconfirmedText,
} from "@/components/shared/form-sheet";
import { FormSteps, type FormStep, type FormStepsControl } from "@/components/shared/form-steps";
import { LeaveDialog } from "@/components/shared/leave-dialog";
import { dropDoubt, lastingNotice, leavesWithAccess, sayDoubt } from "@/components/shared/lasting-notice";
import { useLateSubmit } from "@/components/shared/late-submit";
import { changeNotSaved, serverFailed, staleVersion } from "@/components/shared/messages";
import { readAllAgain } from "@/components/shared/read-again";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { onTextLossSaid } from "@/components/shared/text-loss";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { changeNotRemoved, nothingRemoved, nothingSaved, recordGone, saveUnanswered, saveUnconfirmed } from "../messages";
import type { HeadingRef } from "./record-sheet";

export type Removal<Removed = unknown> = {
  label: string;
  title: string;
  description: string;
  choice?: React.ReactNode;
  confirmLabel: string;
  done: string | ((removed: Removed) => string);
  run: () => Promise<Removed>;
};

// The API asked something before it saves, and the form shows the question: nothing was saved, and nothing failed. It has only
// the text for who is not at the form any more, because an error stays in the memory and in the notices.
export class QuestionAsked extends Error {}

// Longer than a page takes to draw what it read and to say which text went away with it (useLostSheets).
const pageHasSpoken = 200;
const waitForPage = () => new Promise((resolve) => setTimeout(resolve, pageHasSpoken));

export type FieldNames = Record<string, string>;

export const isConflict = (error: Error): error is ApiError => error instanceof ApiError && error.status === 409;
export const isStale = (error: Error) => isConflict(error) && error.detail?.code !== "refused";

export function failureMessage(error: Error) {
  if (!isConflict(error)) return failureText(error);
  return isStale(error) ? staleVersion : (error.detail?.message ?? serverFailed);
}

// For "Recarregar": the sheet closes only after the reading, or it would open again with the old version.
export function useReloadAndClose(close: () => void) {
  const client = useQueryClient();
  const afterSuccess = useAfterSuccess();
  return useMutation({
    mutationFn: () => readAllAgain(client, ["finance"]),
    onSuccess: () => afterSuccess(close, close),
  });
}

export function RecordForm<Input extends FieldValues, Output, Saved, Removed>({
  form,
  recordId,
  onSave,
  done,
  doneTone,
  doneAction,
  fieldNames,
  saveLabel,
  arriving = [],
  blockedBy,
  removal,
  steps,
  headingRef,
  onClose,
  onSaved = onClose,
  children,
}: {
  form: UseFormReturn<Input, unknown, Output>;
  // Of what the form edits: the next answer about it takes the doubt away. What creates has none, because another creation
  // answers nothing about the first.
  recordId?: string;
  onSave: (values: Output) => Promise<Saved>;
  done: string | ((saved: Saved) => string);
  doneTone?: (saved: Saved) => "success" | "warning";
  doneAction?: (saved: Saved) => { label: string; onClick: () => void } | undefined;
  fieldNames?: FieldNames;
  saveLabel?: string;
  // Fields whose list still loads: "Salvar" waits for them.
  arriving?: FieldPath<Input>[];
  // The id of the text that says why nothing here can be saved any more.
  blockedBy?: string;
  removal?: Removal<Removed>;
  // In place of `children`, only to register: with them go neither `removal` nor `blockedBy`.
  steps?: { control: FormStepsControl; items: FormStep[] };
  headingRef: HeadingRef;
  onClose: () => void;
  onSaved?: (saved: Saved) => void;
  children?: React.ReactNode;
}) {
  const client = useQueryClient();
  const element = useRef<HTMLFormElement>(null);
  const sending = useRef(false);
  // The last try without an answer of each write, until a notice says so. A refusal of the next one does not settle it: the
  // first may have been saved, and be what refuses the second.
  const doubts = useRef<{ save?: unknown; removal?: unknown }>({});
  const { waiting, wait, giveUpProps } = useLateSubmit(element, arriving.length > 0);
  const { isDirty } = useFormState({ control: form.control });
  const reload = () => client.invalidateQueries({ queryKey: ["finance"] });
  const save = useMutation({ mutationFn: onSave, onSuccess: reload });
  const afterSuccess = useAfterSuccess();
  const remove = useMutation({ mutationFn: ({ run }: Removal<Removed>) => run(), onSuccess: reload });
  const saving = save.isPending || save.isSuccess;
  const removing = remove.isPending || remove.isSuccess;
  const error = save.error ?? remove.error;

  const isDirtyNow = useRef(isDirty);
  useLayoutEffect(() => {
    isDirtyNow.current = isDirty;
  }, [isDirty]);
  const discards = useRef(false);
  const reloading = useReloadAndClose(() => {
    // Typed during the reading, and nobody agreed to lose it.
    if (discards.current || !isDirtyNow.current) onClose();
  });

  const placeOf = useSheetPlace();
  const describe = useLateDescription();
  const mayBeSaved = useUnconfirmedText();
  const refused = useSheetRefused();

  // A label, because not every removal excludes: "Voltar ao calculado".
  const removalLost = (failure: Error) =>
    maybeDone(failure, `“${removal?.confirmLabel}” foi feito`, "confira antes de repetir");

  // Each of this form, on this record.
  const saveKey = recordId && `${recordId}-${mayBeSaved}`;
  const removeKey = recordId && `${recordId}-removal`;
  const say = (key: string | undefined, text: string) => (key ? sayDoubt(key, text) : toast.error(text, lastingNotice));
  const answered = (key: string | undefined) => {
    if (key) dropDoubt(key);
  };

  // `sent`: the failure again, when what failed was saving what is typed.
  const settleFailure = async (failure: unknown, conflict: { inList: string; elsewhere: string }, sent?: unknown) => {
    sending.current = false;
    const gone = failure instanceof ApiError && failure.status === 404;
    if (gone || (failure instanceof Error && isConflict(failure))) answered(sent ? saveKey : removeKey);
    const place = placeOf();
    if (place === "shown" || place === "hidden") refused(sent);
    // Without an answer the lists are read too: whoever goes to check must see what was saved.
    const unsure = failure instanceof Error && isUnconfirmed(failure);
    const write = sent ? "save" : "removal";
    if (unsure) doubts.current[write] = failure;
    const lost = doubts.current[write];
    const sayUnsure = () => {
      doubts.current[write] = undefined;
      if (sent) say(saveKey, mayBeSaved);
      else if (lost instanceof Error) say(removeKey, removalLost(lost));
    };
    const late = place === "shown" ? undefined : { description: describe(place) };
    const conflictText = place === "hidden" ? conflict.elsewhere : conflict.inList;
    if (gone) toast.error(recordGone, late);
    else if (late && lost) {
      // Why this one was refused passes, and what became of the first stays.
      if (!unsure && failure instanceof Error && !isStale(failure)) toast.error(failureMessage(failure));
      sayUnsure();
    } else if (late && failure instanceof Error) toast.error(isStale(failure) ? conflictText : failureMessage(failure), late);
    const needsReading = unsure || (failure instanceof ApiError && !isStale(failure));
    if ((place === "shown" || place === "hidden") && !needsReading) return;
    let lossWasSaid = false;
    const stop = onTextLossSaid(() => {
      lossWasSaid = true;
    });
    await reload();
    if (lost) await waitForPage();
    // The reading that took the sheet away may have come at the end of that time: the page still has to speak.
    if (lost && placeOf() === "gone" && !lossWasSaid) await waitForPage();
    stop();
    if (gone) afterSuccess(onClose, onClose);
    // What was read again may have taken the form away.
    const placeNow = placeOf();
    if (gone || late || placeNow === "shown" || !(failure instanceof Error)) return;
    if (!unsure) toast.error(failureMessage(failure), lost ? undefined : { description: describe(placeNow) });
    // Another try may have been sent during the reading, and says by itself what came of it.
    // The page speaks of what was typed, and never of a removal.
    if (lost && placeNow === "gone" && (!sent || !lossWasSaid) && !sending.current && doubts.current[write] === lost) sayUnsure();
  };

  const send = async (values: Output) => {
    if (sending.current || blockedBy || reloading.isPending) return;
    sending.current = true;
    reloading.reset();
    remove.reset();
    let saved: Saved;
    try {
      saved = await save.mutateAsync(values);
    } catch (failure) {
      if (failure instanceof QuestionAsked) {
        sending.current = false;
        save.reset();
        const place = placeOf();
        if (place === "shown" || place === "hidden") refused();
        if (place !== "shown") toast.error(failure.message, { description: describe(place) });
        return;
      }
      if (showFieldFailure(form, failure, fieldNames)) {
        save.reset();
        // Also on a page left behind: whoever comes back would find another step, with nothing said.
        const place = placeOf();
        if (place === "shown" || place === "hidden") steps?.control.showProblem();
      }
      return settleFailure(failure, { inList: nothingSaved, elsewhere: changeNotSaved }, failure);
    }
    doubts.current.save = undefined;
    answered(saveKey);
    const action = doneAction?.(saved);
    leavesWithAccess(
      toast[doneTone?.(saved) ?? "success"](typeof done === "string" ? done : done(saved), {
        action,
        ...(action && { duration: 10_000 }),
      }),
    );
    afterSuccess(() => onSaved(saved), onClose);
  };

  const confirmRemoval = async () => {
    if (sending.current || !removal || reloading.isPending) return;
    sending.current = true;
    reloading.reset();
    save.reset();
    let removed: Removed;
    try {
      removed = await remove.mutateAsync(removal);
    } catch (failure) {
      return settleFailure(failure, { inList: nothingRemoved, elsewhere: changeNotRemoved });
    }
    doubts.current.removal = undefined;
    answered(removeKey);
    toast.success(typeof removal.done === "string" ? removal.done : removal.done(removed));
    afterSuccess(onClose, onClose);
  };

  const waitForLists = (errors: FieldErrors<Input>) => {
    if (Object.keys(errors).every((name) => arriving.some((late) => late === name))) wait();
    else steps?.control.showProblem();
  };
  const submit = () => form.handleSubmit(send, waitForLists)();

  return (
    <form
      ref={element}
      noValidate
      method="post"
      onSubmit={(event) => {
        event.preventDefault();
        void (steps ? steps.control.submit(submit) : submit());
      }}
      className="space-y-6"
      {...giveUpProps}
    >
      {error && (
        <WriteFailure
          error={error}
          unconfirmed={save.error ? (save.error instanceof ApiError ? saveUnconfirmed : saveUnanswered) : removalLost(error)}
          typed={isDirty}
          reloading={{
            ...reloading,
            mutate: () => {
              discards.current = isDirty;
              reloading.mutate();
            },
          }}
        />
      )}
      {children}
      {removal && (
        <div className="border-t pt-6">
          <ConfirmDialog
            trigger={
              <Button type="button" variant="destructive" className="h-11 w-full" aria-disabled={saving || removing || reloading.isPending}>
                {removing ? "Aguarde…" : removal.label}
              </Button>
            }
            title={removal.title}
            description={removal.description}
            confirmLabel={removal.confirmLabel}
            onConfirm={() => void confirmRemoval()}
            headingRef={headingRef}
          >
            {removal.choice}
          </ConfirmDialog>
        </div>
      )}
      {steps ? (
        <FormSteps
          control={steps.control}
          steps={steps.items}
          dirty={isDirty}
          pending={saving || waiting}
          saveLabel={saveLabel}
          onSave={() => void submit()}
        />
      ) : (
        <FormSheetFooter
          dirty={isDirty}
          pending={saving || removing || waiting || reloading.isPending || Boolean(blockedBy)}
          isChecking={(reloading.isPending || Boolean(blockedBy)) && !saving && !removing}
          pendingLabel={removing || ((reloading.isPending || blockedBy) && !saving) ? (saveLabel ?? "Salvar") : undefined}
          describedBy={blockedBy}
        >
          {saveLabel}
        </FormSheetFooter>
      )}
    </form>
  );
}

export function WriteFailure({
  error,
  unconfirmed,
  typed = false,
  reloading: { isPending, isError, mutate },
}: {
  error: Error;
  unconfirmed?: string;
  // There is text not saved, which "Recarregar" throws away: it asks first.
  typed?: boolean;
  // Of `useReloadAndClose`.
  reloading: { isPending: boolean; isError: boolean; mutate: () => void };
}) {
  const [asking, setAsking] = useState(false);
  const reloadRef = useRef<HTMLButtonElement>(null);
  // The toast already says that the record is gone, and the sheet closes.
  if (error instanceof ApiError && error.status === 404) return null;
  if (!isConflict(error)) return <SaveFailure error={error} unconfirmed={unconfirmed} />;
  return (
    <div ref={focusOnMount} data-slot="save-failure" tabIndex={-1}>
      <FormAlert>
        <p>{failureMessage(error)}</p>
        {isStale(error) && (
          <>
            <Button
              ref={reloadRef}
              type="button"
              variant="outline"
              className="mt-2 h-11 text-foreground aria-disabled:opacity-50 md:h-9"
              aria-disabled={isPending}
              onClick={() => {
                if (isPending) return;
                if (typed) setAsking(true);
                else mutate();
              }}
            >
              {isPending ? "Recarregando…" : "Recarregar"}
            </Button>
            <p role="status" className="empty:sr-only">
              {isError && "Não foi possível recarregar. Tente de novo."}
            </p>
          </>
        )}
      </FormAlert>
      <LeaveDialog
        open={asking}
        onStay={() => setAsking(false)}
        onLeave={() => {
          setAsking(false);
          mutate();
        }}
        fallbackFocus={reloadRef}
        title="Descartar o que você digitou?"
        description="O que você digitou será perdido."
        leaveLabel="Descartar"
        staysAfterLeaving
      />
    </div>
  );
}
