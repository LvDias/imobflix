"use client";

import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { FormProvider, type FieldValues, type Path, type UseFormReturn } from "react-hook-form";
import { toast } from "sonner";
import { FormSheet, FormSheetFooter, useLateFailure, useLeavingSheet } from "@/components/shared/form-sheet";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { ApiError } from "@/lib/api/client";
import type { Editor } from "./use-editors";

type Reload<Item> = (id: string) => Promise<Item | undefined>;

export type RecordFormProps<Item> = {
  record: Item;
  field: string | undefined;
  onSaved: () => void;
  onReload: () => Promise<unknown>;
};

export function RecordSheet<Item extends { id: string }>({
  title,
  record,
  reload,
  editor,
  children,
}: {
  title: string;
  record: Item;
  reload: Reload<Item>;
  editor: Editor;
  children: (props: RecordFormProps<Item>) => React.ReactNode;
}) {
  return (
    <FormSheet title={title} {...editor.sheet}>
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
  }

  // A save that ends after the sheet was discarded and opened again must not close the new one.
  function closeOwn() {
    if (document.getElementById(id)) onSaved();
  }

  return (
    <div key={start.reloads} id={id}>
      {children({ record: start.record, field, onSaved: closeOwn, onReload })}
    </div>
  );
}

export function RecordForm<Values extends FieldValues>({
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
  children,
}: Omit<RecordFormProps<unknown>, "record"> & {
  form: UseFormReturn<Values>;
  // The API says that the record is not there any more.
  onGone: () => void;
  save: (values: Values) => Promise<unknown>;
  // False stops the save without a failure: the form has something to ask first.
  isReady?: (values: Values) => Promise<boolean>;
  // True when the form itself shows this refusal.
  isHandled?: (error: unknown) => boolean;
  fieldNames?: Record<string, string>;
  done?: string | ((values: Values) => string);
  saveLabel?: string;
  notice?: React.ReactNode;
  children: React.ReactNode;
}) {
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure();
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
    try {
      if (isReady && !(await isReady(values))) return;
      // Discarded, or being asked whether to discard, while `isReady` waited: nothing was sent yet, and nothing is.
      if (leaving.current) return;
      await save(values);
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) onGone();
      if (saidLate(error) || isHandled?.(error) || showFieldFailure(form, error, fieldNames)) return;
      if (error instanceof Error) setFailure(error);
      return;
    }
    toast.success(typeof done === "string" ? done : done(values));
    onSaved();
  }

  return (
    <FormProvider {...form}>
      <form
        noValidate
        className="space-y-6"
        onSubmit={(event) => {
          event.preventDefault();
          if (!isSubmitting) void form.handleSubmit(submit)();
        }}
      >
        {failure && <SaveFailure error={failure} onReload={onReload} />}
        {children}
        {notice}
        <FormSheetFooter dirty={isDirty} pending={isSubmitting}>
          {saveLabel}
        </FormSheetFooter>
      </form>
    </FormProvider>
  );
}
