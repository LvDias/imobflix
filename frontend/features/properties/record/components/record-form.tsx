"use client";

import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { FormProvider, type FieldValues, type Path, type UseFormReturn } from "react-hook-form";
import { toast } from "sonner";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { beforeSending, FormSheet, FormSheetFooter, useLateFailure, useLeavingSheet, useRereadAfterDoubt } from "@/components/shared/form-sheet";
import { recordGone } from "@/components/shared/messages";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { ApiError } from "@/lib/api/client";
import type { Editor } from "./use-editors";

type Reload<Item> = (id: string) => Promise<Item | undefined>;

export type RecordFormProps<Item> = {
  record: Item;
  // As in `useLateFailure`.
  recordId?: string;
  field: string | undefined;
  onSaved: () => void;
  // False when the record is not there any more.
  onReload: () => Promise<boolean>;
};

export function RecordSheet<Item extends { id: string }>({
  title,
  record,
  reload,
  editor,
  roomy,
  children,
}: {
  title: string;
  record: Item;
  reload: Reload<Item>;
  editor: Editor;
  roomy?: boolean;
  children: (props: RecordFormProps<Item>) => React.ReactNode;
}) {
  return (
    <FormSheet title={title} roomy={roomy} {...editor.sheet}>
      <Snapshot record={record} reload={reload} field={editor.field} onSaved={() => editor.sheet.onOpenChange(false)}>
        {children}
      </Snapshot>
    </FormSheet>
  );
}

// The form keeps the version it opened with, so that what others save meanwhile is noticed and not overwritten.
function Snapshot<Item extends { id: string }>({
  record,
  reload,
  field,
  onSaved,
  children,
}: Omit<RecordFormProps<Item>, "onReload"> & {
  reload: Reload<Item>;
  children: (props: RecordFormProps<Item>) => React.ReactNode;
}) {
  const [start, setStart] = useState({ record, reloads: 0 });
  const id = useId();

  async function onReload() {
    const current = await reload(record.id);
    if (current) setStart(({ reloads }) => ({ record: current, reloads: reloads + 1 }));
    return current !== undefined;
  }

  // A save that ends after the sheet was discarded and opened again must not close the new one.
  function closeOwn() {
    if (document.getElementById(id)) onSaved();
  }

  return (
    <div key={start.reloads} id={id}>
      {children({ record: start.record, recordId: start.record.id, field, onSaved: closeOwn, onReload })}
    </div>
  );
}

export function RecordForm<Values extends FieldValues, Saved>({
  form,
  onGone,
  field,
  save,
  isReady,
  isHandled,
  fieldNames,
  done = "Dados salvos.",
  saveLabel,
  notice,
  onSaved,
  onReload,
  keepsTyped = false,
  unconfirmed,
  recordId,
  goneText,
  savesOnlyOnButton = false,
  isEarly,
  children,
}: Omit<RecordFormProps<unknown>, "record"> & {
  form: UseFormReturn<Values>;
  // The API says that the record is not there any more.
  onGone: () => void;
  save: (values: Values) => Promise<Saved>;
  // False stops the save without a failure: the form has something to ask first.
  isReady?: (values: Values) => Promise<boolean>;
  // True when the form itself shows this refusal.
  isHandled?: (error: unknown) => boolean;
  fieldNames?: Record<string, string>;
  done?: string | ((values: Values, saved: Saved) => string);
  saveLabel?: string;
  notice?: React.ReactNode;
  // `onReload` puts what was typed back.
  keepsTyped?: boolean;
  // Said when the answer was lost with the sheet already closed.
  unconfirmed?: string;
  // Said when "Recarregar" does not find it. The sheet stays open, so that the text can be copied.
  goneText?: string;
  // Enter in a field would save a long form halfway.
  savesOnlyOnButton?: boolean;
  // Of `useEarlyStep`, when the form is the last step of others.
  isEarly?: boolean;
  children: React.ReactNode;
}) {
  const [failure, setFailure] = useState<Error>();
  const [isGone, setIsGone] = useState(false);
  const saidLate = useLateFailure(unconfirmed, { recordId });
  const rereadAfter = useRereadAfterDoubt(onReload);
  const isLeaving = useLeavingSheet();
  const leaving = useRef(false);
  const { isDirty, isSubmitting } = form.formState;
  const { setFocus } = form;

  useLayoutEffect(() => {
    leaving.current = isLeaving;
    return () => {
      leaving.current = true;
    };
  }, [isLeaving]);

  useEffect(() => {
    if (!field) return;
    setFocus(field as Path<Values>);
    // The box of a radio group says nothing by itself: the chosen option does, or the first one.
    const box = document.activeElement?.matches('[role="radiogroup"]') ? document.activeElement : null;
    const option = box?.querySelector('[aria-checked="true"]') ?? box?.querySelector('[role="radio"]');
    if (option instanceof HTMLElement) option.focus();
  }, [field, setFocus]);

  async function submit(values: Values) {
    setFailure(undefined);
    setIsGone(false);
    let saved: Saved;
    try {
      if (isReady && !(await beforeSending(isReady(values)))) return;
      // Discarded, or being asked whether to discard, while `isReady` waited: nothing was sent yet, and nothing is.
      if (leaving.current) return;
      saved = await save(values);
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) onGone();
      rereadAfter(error);
      if (saidLate(error) || isHandled?.(error) || showFieldFailure(form, error, fieldNames)) return;
      if (error instanceof Error) setFailure(error);
      return;
    }
    saidLate.answered();
    toast.success(typeof done === "string" ? done : done(values, saved));
    onSaved();
  }

  return (
    <FormProvider {...form}>
      <form
        noValidate
        className="space-y-6"
        onKeyDown={(event) => {
          if (savesOnlyOnButton && event.key === "Enter" && event.target instanceof HTMLInputElement) event.preventDefault();
        }}
        onSubmit={(event) => {
          event.preventDefault();
          if (!isSubmitting) void form.handleSubmit(submit)();
        }}
      >
        {failure && (
          <SaveFailure
            error={failure}
            keepsTyped={keepsTyped}
            onReload={async () => {
              const isThere = await onReload();
              if (keepsTyped || !isThere) setFailure(undefined);
              if (!isThere) setIsGone(true);
            }}
          />
        )}
        {isGone && (
          <div ref={focusOnMount} tabIndex={-1}>
            <FormAlert>{goneText ?? recordGone}</FormAlert>
          </div>
        )}
        {children}
        {notice}
        <FormSheetFooter dirty={isDirty} pending={isSubmitting} disabled={isEarly}>
          {saveLabel}
        </FormSheetFooter>
      </form>
    </FormProvider>
  );
}
