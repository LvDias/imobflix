"use client";

import { useState } from "react";
import type { FieldValues, UseFormReturn } from "react-hook-form";
import { toast } from "sonner";
import { FormSheet, FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";

export type PropertyFormProps<Data> = { start: Data; onSaved: () => void; onReload: () => Promise<unknown> };

export function PropertySheet<Data>({
  title,
  data,
  reload,
  control,
  children,
}: {
  title: string;
  data: Data;
  reload: () => Promise<Data | undefined>;
  control: SheetControl;
  children: (props: PropertyFormProps<Data>) => React.ReactNode;
}) {
  return (
    <FormSheet title={title} {...control.sheet}>
      <Snapshot data={data} reload={reload} onSaved={() => control.sheet.onOpenChange(false)}>
        {children}
      </Snapshot>
    </FormSheet>
  );
}

function Snapshot<Data>({
  data,
  reload,
  onSaved,
  children,
}: {
  data: Data;
  reload: () => Promise<Data | undefined>;
  onSaved: () => void;
  children: (props: PropertyFormProps<Data>) => React.ReactNode;
}) {
  const [start, setStart] = useState({ data, reloads: 0 });

  async function onReload() {
    const current = await reload();
    if (current) setStart(({ reloads }) => ({ data: current, reloads: reloads + 1 }));
  }

  return <div key={start.reloads}>{children({ start: start.data, onSaved, onReload })}</div>;
}

export function PropertyForm<Input extends FieldValues, Output>({
  form,
  formRef,
  fieldNames,
  before,
  save,
  notice,
  submitLabel,
  onSaved,
  onReload,
  children,
}: Omit<PropertyFormProps<unknown>, "start"> & {
  form: UseFormReturn<Input, unknown, Output>;
  formRef?: React.Ref<HTMLFormElement>;
  fieldNames?: Record<string, string>;
  before: (values: Output) => Promise<boolean>;
  save: (values: Output) => Promise<unknown>;
  notice: string;
  submitLabel?: string;
  children: React.ReactNode;
}) {
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure();
  const { isDirty, isSubmitting } = form.formState;

  const submit = form.handleSubmit(async (values) => {
    setFailure(undefined);
    try {
      if (!(await before(values))) return;
      await save(values);
    } catch (error) {
      if (!saidLate(error) && !showFieldFailure(form, error, fieldNames) && error instanceof Error) setFailure(error);
      return;
    }
    toast.success(notice);
    onSaved();
  });

  return (
    <form
      ref={formRef}
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        if (!isSubmitting) void submit();
      }}
    >
      {failure && <SaveFailure error={failure} onReload={onReload} />}
      {children}
      <FormSheetFooter dirty={isDirty} pending={isSubmitting}>
        {submitLabel}
      </FormSheetFooter>
    </form>
  );
}
