"use client";

import { useId, useLayoutEffect, useRef, useState } from "react";
import type { FieldValues, UseFormReturn } from "react-hook-form";
import { toast } from "sonner";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { beforeSending, FormSheet, FormSheetFooter, useLateFailure, useLeavingSheet } from "@/components/shared/form-sheet";
import { FormSteps, type FormStep, type FormStepsControl } from "@/components/shared/form-steps";
import { lastingNotice, leavesWithAccess } from "@/components/shared/lasting-notice";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { onTextLossSaid } from "@/components/shared/text-loss";
import { Button } from "@/components/ui/button";
import { SheetClose } from "@/components/ui/sheet";
import { useTyped, type OnTyped } from "@/features/customers/shared/components/use-lost-documents";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";

type Landing = Parameters<SheetControl["landOn"]>[0];

// Thrown by `reload` when what the sheet changes no longer exists: there is nothing newer to show, only the reason.
export class Gone extends Error {}

// Somebody of the rental was anonymized: nothing more is saved in it.
const isErased = (error: Error | undefined) =>
  error instanceof ApiError && error.detail !== undefined && "reason" in error.detail && error.detail.reason === "person_erased";

export type PropertyFormProps<Data> = {
  start: Data;
  // With `landing`, the focus goes there instead of back to the button that opened the sheet.
  onSaved: (landing?: Landing) => void;
  onReload: () => Promise<unknown>;
  onTyped?: OnTyped;
};

const ignore = () => {};

export function PropertySheet<Data>({
  title,
  description,
  data,
  reload,
  control,
  children,
}: {
  title: string;
  description?: string;
  data: Data;
  reload: () => Promise<Data | undefined>;
  control: SheetControl & { onTyped?: OnTyped };
  children: (props: PropertyFormProps<Data>) => React.ReactNode;
}) {
  return (
    <FormSheet title={title} description={description} {...control.sheet}>
      <Snapshot
        data={data}
        reload={reload}
        onTyped={control.onTyped}
        onSaved={(landing) => {
          if (landing) control.landOn(landing);
          control.sheet.onOpenChange(false);
        }}
      >
        {children}
      </Snapshot>
    </FormSheet>
  );
}

function Snapshot<Data>({
  data,
  reload,
  onTyped,
  onSaved,
  children,
}: {
  data: Data;
  reload: () => Promise<Data | undefined>;
  onTyped: OnTyped | undefined;
  onSaved: PropertyFormProps<Data>["onSaved"];
  children: (props: PropertyFormProps<Data>) => React.ReactNode;
}) {
  const id = useId();
  const [start, setStart] = useState({ data, reloads: 0 });

  async function onReload() {
    const current = await reload();
    if (current) setStart(({ reloads }) => ({ data: current, reloads: reloads + 1 }));
  }

  // A save that ends after the sheet was discarded and opened again must not close the new one.
  const closeOwn: typeof onSaved = (landing) => {
    if (document.getElementById(id)) onSaved(landing);
  };

  return (
    <div key={start.reloads} id={id}>
      {children({ start: start.data, onSaved: closeOwn, onReload, onTyped })}
    </div>
  );
}

export function PropertyForm<Input extends FieldValues, Output>({
  form,
  formRef,
  fieldNames,
  before,
  save,
  recordId,
  unconfirmed,
  explain,
  notice,
  whatIsLeft,
  submitLabel,
  pendingLabel,
  steps,
  onSaved,
  onReload,
  onTyped = ignore,
  children,
}: Omit<PropertyFormProps<unknown>, "start"> & {
  form: UseFormReturn<Input, unknown, Output>;
  formRef?: React.Ref<HTMLFormElement>;
  fieldNames?: Record<string, string>;
  before: (values: Output) => Promise<boolean>;
  // `isLeaving` says, at any moment, whether the sheet was discarded or is asking about it. False stops without a failure.
  save: (values: Output, isLeaving: () => boolean) => Promise<unknown>;
  // As in `useLateFailure`.
  recordId?: string;
  // What to say when the answer of `save` was lost.
  unconfirmed?: (error: unknown, hasLeft: boolean) => string | undefined;
  // What to show in place of the common failure while the sheet is open, after reading again what it needs.
  explain?: (error: Error) => Promise<React.ReactNode>;
  notice: string;
  // What is still to be done elsewhere, under the notice, which then stays until it is closed.
  whatIsLeft?: (values: Output) => string | undefined;
  submitLabel?: string;
  pendingLabel?: string;
  // In place of `children`.
  steps?: { control: FormStepsControl; items: FormStep[] };
  children?: React.ReactNode;
}) {
  const [failure, setFailure] = useState<{ error: Error; unconfirmed?: string }>();
  const [explained, setExplained] = useState<React.ReactNode>();
  const saidLate = useLateFailure(undefined, { recordId });
  const isLeaving = useLeavingSheet();
  const leaving = useRef(false);
  const { isDirty, isSubmitting } = form.formState;
  useTyped({ isDirty, isSubmitting }, onTyped);

  useLayoutEffect(() => {
    leaving.current = isLeaving;
    return () => {
      leaving.current = true;
    };
  }, [isLeaving]);

  async function reload() {
    try {
      await onReload();
    } catch (error) {
      if (!(error instanceof Gone)) throw error;
      setFailure({ error });
    }
  }

  async function submit(values: Output) {
    setFailure(undefined);
    setExplained(undefined);
    try {
      if (!(await beforeSending(before(values)))) return;
      // Nothing was sent yet, and nothing is.
      if (leaving.current) return;
      if ((await save(values, () => leaving.current)) === false) return;
    } catch (error) {
      if (saidLate(error, unconfirmed?.(error, true)) || !(error instanceof Error)) return;
      if (showFieldFailure(form, error, fieldNames)) return steps?.control.showProblem();
      // The page may go away during the reading, and say by itself what became of the text.
      let wasSaid = false;
      const stop = onTextLossSaid(() => {
        wasSaid = true;
      });
      const explanation = await explain?.(error);
      stop();
      if (wasSaid && leaving.current) return;
      if (!explanation) setFailure({ error, unconfirmed: unconfirmed?.(error, false) });
      else if (!saidLate(error, unconfirmed?.(error, true))) setExplained(explanation);
      return;
    }
    saidLate.answered();
    const description = whatIsLeft?.(values);
    leavesWithAccess(toast.success(notice, description ? { ...lastingNotice, description } : undefined));
    onSaved();
  }

  const send = () => form.handleSubmit(submit, () => steps?.control.showProblem())();
  const close = isErased(failure?.error) && (
    <SheetClose asChild>
      <Button variant="outline" type="button" className="h-11 w-full">
        Fechar
      </Button>
    </SheetClose>
  );

  return (
    <form
      ref={formRef}
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        if (!isSubmitting) void (steps ? steps.control.submit(send) : send());
      }}
    >
      {failure?.error instanceof Gone ? (
        <div ref={focusOnMount} data-slot="save-failure" tabIndex={-1}>
          <FormAlert>{failure.error.message}</FormAlert>
        </div>
      ) : (
        failure && <SaveFailure {...failure} onReload={reload} />
      )}
      {explained}
      {children}
      {steps ? (
        <FormSteps
          control={steps.control}
          steps={steps.items}
          dirty={isDirty}
          pending={isSubmitting}
          saveLabel={submitLabel}
          pendingLabel={pendingLabel}
          onSave={() => void send()}
          footer={close || undefined}
        />
      ) : (
        close || (
          <FormSheetFooter dirty={isDirty} pending={isSubmitting} pendingLabel={pendingLabel}>
            {submitLabel}
          </FormSheetFooter>
        )
      )}
    </form>
  );
}
