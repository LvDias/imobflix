"use client";

import { useRef, useState } from "react";
import { FormProvider, type FieldValues, type UseFormReturn } from "react-hook-form";
import { toast } from "sonner";
import { FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { StepFooter } from "./step-footer";

// Where a form of the site is: in a step of the first time, or in a sheet of the page.
export type FormPlace = {
  onSaved: () => void;
  onReload: () => Promise<unknown>;
  step?: { name: string; onBack?: () => void };
};

export function SettingForm<Values extends FieldValues, Output>({
  form,
  save,
  isSaved,
  isHandled,
  step,
  onSaved,
  onReload,
  children,
}: FormPlace & {
  form: UseFormReturn<Values, unknown, Output>;
  save: (values: Output) => Promise<unknown>;
  // A step with nothing to save only goes on.
  isSaved: boolean;
  // True when the form itself shows this refusal.
  isHandled?: (error: unknown) => boolean;
  children: React.ReactNode;
}) {
  const [failure, setFailure] = useState<Error>();
  const ref = useRef<HTMLFormElement>(null);
  const saidLate = useLateFailure(undefined, { recordId: "my-site", ...(step && { name: step.name, formRef: ref }) });
  const { isDirty, isSubmitting } = form.formState;

  async function submit(values: Output) {
    setFailure(undefined);
    if (!step || isDirty || !isSaved) {
      try {
        await save(values);
      } catch (error) {
        if (saidLate(error) || isHandled?.(error) || showFieldFailure(form, error)) return;
        if (error instanceof Error) setFailure(error);
        return;
      }
      saidLate.answered();
      if (!step) toast.success("Dados salvos.");
    }
    // Closed, or left, while it was being saved: another one may be open now.
    if (ref.current?.isConnected) onSaved();
  }

  return (
    <FormProvider {...form}>
      <form
        ref={ref}
        noValidate
        className="space-y-6"
        data-sending={isSubmitting || undefined}
        onSubmit={(event) => {
          event.preventDefault();
          if (!isSubmitting) void form.handleSubmit(submit)();
        }}
      >
        {failure && <SaveFailure error={failure} onReload={onReload} />}
        {children}
        {step ? (
          <StepFooter pending={isSubmitting} dirty={isDirty} onBack={step.onBack} />
        ) : (
          <FormSheetFooter dirty={isDirty} pending={isSubmitting} />
        )}
      </form>
    </FormProvider>
  );
}
