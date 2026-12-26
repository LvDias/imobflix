"use client";

import { useState } from "react";
import { FormProvider, type FieldValues, type UseFormReturn } from "react-hook-form";
import { toast } from "sonner";
import { FormSheet, FormSheetFooter, useLateFailure, useRereadAfterDoubt } from "@/components/shared/form-sheet";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { ApiError } from "@/lib/api/client";
import { useDealWrites, type Deal } from "../api/use-deal";
import { isRefused, useFailureReport } from "./failure-report";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";

export type DealFormProps = { deal: Deal; onSaved: () => void; onReload: () => Promise<unknown> };

export function DealSheet({
  title,
  noticeName,
  deal,
  control,
  children,
}: {
  title: string;
  // As in FormSheet.
  noticeName?: string;
  deal: Deal;
  control: SheetControl;
  children: (props: DealFormProps) => React.ReactNode;
}) {
  return (
    <FormSheet title={title} noticeName={noticeName} {...control.sheet}>
      <Snapshot deal={deal} onSaved={() => control.sheet.onOpenChange(false)}>
        {children}
      </Snapshot>
    </FormSheet>
  );
}

function Snapshot({
  deal,
  onSaved,
  children,
}: {
  deal: Deal;
  onSaved: () => void;
  children: (props: DealFormProps) => React.ReactNode;
}) {
  const { reload } = useDealWrites(deal.id);
  const [start, setStart] = useState({ deal, reloads: 0 });

  async function onReload() {
    const current = await reload();
    if (current) setStart(({ reloads }) => ({ deal: current, reloads: reloads + 1 }));
  }

  return <div key={start.reloads}>{children({ deal: start.deal, onSaved, onReload })}</div>;
}

export function DealForm<Input extends FieldValues, Output>({
  form,
  deal,
  recordId,
  save,
  unconfirmed,
  fieldNames,
  before,
  formRef,
  done = "Dados salvos.",
  saveLabel,
  pendingLabel,
  onSaved,
  onReload,
  children,
}: DealFormProps & {
  form: UseFormReturn<Input, unknown, Output>;
  // As in `useLateFailure`.
  recordId?: string;
  save: (values: Output) => Promise<unknown>;
  // What to say when the answer of `save` was lost, in the form or, after the person left it, in a notice.
  unconfirmed?: (error: Error, hasLeft: boolean) => string | undefined;
  fieldNames?: () => Record<string, string>;
  before?: (values: Output) => Promise<boolean>;
  formRef?: React.Ref<HTMLFormElement>;
  done?: string;
  saveLabel?: string;
  pendingLabel?: string;
  children: React.ReactNode;
}) {
  const { reload } = useDealWrites(deal.id);
  const report = useFailureReport(deal.id);
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure(undefined, { recordId: recordId });
  const rereadAfter = useRereadAfterDoubt(reload);
  const { isDirty, isSubmitting } = form.formState;

  const submit = form.handleSubmit(async (values) => {
    setFailure(undefined);
    try {
      if (before && !(await before(values))) return;
      await save(values);
    } catch (error) {
      if (isRefused(error)) {
        await report(error);
        onSaved();
        return;
      }
      if (error instanceof ApiError && error.status === 404) void reload().catch(() => {});
      if (!(error instanceof Error)) return;
      rereadAfter(error);
      if (!saidLate(error, unconfirmed?.(error, true)) && !showFieldFailure(form, error, fieldNames?.())) setFailure(error);
      return;
    }
    saidLate.answered();
    toast.success(done);
    onSaved();
  });

  return (
    <FormProvider {...form}>
      <form
        ref={formRef}
        noValidate
        className="space-y-6"
        onSubmit={(event) => {
          event.preventDefault();
          if (!isSubmitting) void submit();
        }}
      >
        {failure && <SaveFailure error={failure} unconfirmed={unconfirmed?.(failure, false)} onReload={onReload} />}
        {children}
        <FormSheetFooter dirty={isDirty} pending={isSubmitting} pendingLabel={pendingLabel}>
          {saveLabel}
        </FormSheetFooter>
      </form>
    </FormProvider>
  );
}
