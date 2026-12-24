"use client";

import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { FormProvider, type FieldValues, type Path, type UseFormReturn } from "react-hook-form";
import { toast } from "sonner";
import { FormSheet, FormSheetFooter, useLateFailure, useLeavingSheet } from "@/components/shared/form-sheet";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { ApiError } from "@/lib/api/client";
import { usePropertyWrites, type Property } from "../../shared/api/use-properties";
import type { Editor } from "./use-editors";

export type PropertyFormProps = {
  property: Property;
  field: string | undefined;
  onSaved: () => void;
  onReload: () => Promise<unknown>;
};

export function PropertySheet({
  title,
  property,
  editor,
  children,
}: {
  title: string;
  property: Property;
  editor: Editor;
  children: (props: PropertyFormProps) => React.ReactNode;
}) {
  return (
    <FormSheet title={title} {...editor.sheet}>
      <Snapshot property={property} field={editor.field} onSaved={() => editor.sheet.onOpenChange(false)}>
        {children}
      </Snapshot>
    </FormSheet>
  );
}

// The form keeps the version it opened with, so that what others save meanwhile is noticed and not overwritten.
function Snapshot({
  property,
  field,
  onSaved,
  children,
}: Omit<PropertyFormProps, "onReload"> & { children: (props: PropertyFormProps) => React.ReactNode }) {
  const { reload } = usePropertyWrites();
  const [start, setStart] = useState({ property, reloads: 0 });
  const id = useId();

  async function onReload() {
    const current = await reload(property.id);
    if (current) setStart(({ reloads }) => ({ property: current, reloads: reloads + 1 }));
  }

  // A save that ends after the sheet was discarded and opened again must not close the new one.
  function closeOwn() {
    if (document.getElementById(id)) onSaved();
  }

  return (
    <div key={start.reloads} id={id}>
      {children({ property: start.property, field, onSaved: closeOwn, onReload })}
    </div>
  );
}

export function PropertyForm<Values extends FieldValues>({
  form,
  property,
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
}: PropertyFormProps & {
  form: UseFormReturn<Values>;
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
  const { reload } = usePropertyWrites();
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
    if (field) setFocus(field as Path<Values>);
  }, [field, setFocus]);

  async function submit(values: Values) {
    setFailure(undefined);
    try {
      if (isReady && !(await isReady(values))) return;
      // Discarded, or being asked whether to discard, while `isReady` waited: nothing was sent yet, and nothing is.
      if (leaving.current) return;
      await save(values);
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) void reload(property.id).catch(() => {});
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
