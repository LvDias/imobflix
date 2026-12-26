"use client";

import Link from "next/link";
import { useEffectEvent, useLayoutEffect, useState, useSyncExternalStore } from "react";
import { get, type FieldValues, type Path, type UseFormReturn } from "react-hook-form";
import { failureText, focusOnMount, isTermsOutdated } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { staleVersion } from "@/components/shared/messages";
import { SubmitButton } from "@/components/shared/submit-button";
import { TermsChanged, TermsRefusal } from "@/components/shared/terms-watch";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { useSaveStep, type Profile, type StepChange } from "../api/use-profile";
import { StepLink, type OpenStep } from "./step-link";
import { savedStep, steps, type StepKey } from "./steps";

export type StepProps = {
  profile: Profile;
  onDirtyChange: (dirty: boolean) => void;
  onSaved: () => void;
  onReload: () => Promise<void>;
  onOpen: OpenStep;
};

const subscribeNever = () => () => {};

function formPath(field: string) {
  return field.replace(/\[(\d+)\]/g, ".$1").replace(/^phones\.\d+$/, "$&.number");
}

export function StepForm<Values extends FieldValues>({
  step,
  form,
  change,
  children,
  profile,
  onDirtyChange,
  onSaved,
  onReload,
  onOpen,
}: StepProps & {
  step: StepKey;
  form: UseFormReturn<Values>;
  change: (values: Values, version: number) => StepChange;
  children: React.ReactNode;
}) {
  const interactive = useSyncExternalStore(subscribeNever, () => true, () => false);
  const [version] = useState(() => savedStep(profile, step)?.version ?? 0);
  const { mutateAsync, isPending } = useSaveStep();
  const [failure, setFailure] = useState<Error>();
  const { isDirty } = form.formState;
  const reportDirty = useEffectEvent(onDirtyChange);

  // As early as `useLeaveGuard`.
  useLayoutEffect(() => reportDirty(isDirty), [isDirty]);

  const position = steps.findIndex(({ key }) => key === step);
  const last = position === steps.length - 1;

  const submit = form.handleSubmit(async (values) => {
    setFailure(undefined);
    try {
      await mutateAsync(change(values, version));
    } catch (error) {
      if (!(error instanceof Error)) return;
      const detail = error instanceof ApiError && error.status === 422 ? error.detail : undefined;
      const path = detail?.field && formPath(detail.field);
      if (path && get(form.getValues(), path) !== undefined) {
        form.setError(path as Path<Values>, { message: detail?.message }, { shouldFocus: true });
      } else setFailure(error);
      return;
    }
    onSaved();
  });

  return (
    <form noValidate method="post" onSubmit={submit}>
      <fieldset disabled={!interactive} className="min-w-0 space-y-8">
        {failure && isTermsOutdated(failure) && <TermsRefusal />}
        {failure && !isTermsOutdated(failure) && (
          <div ref={focusOnMount} tabIndex={-1}>
            <FormAlert>
              {failure instanceof ApiError && failure.status === 409 ? (
                <StaleVersion onReload={onReload} />
              ) : (
                failureText(failure)
              )}
            </FormAlert>
          </div>
        )}
        {children}
        <TermsChanged dirty={isDirty} />
        <div className="flex flex-col gap-3 md:flex-row">
          <div className="md:w-52">
            <SubmitButton pending={isPending} pendingLabel="Salvando…">
              {last ? "Salvar e concluir" : "Salvar e continuar"}
            </SubmitButton>
          </div>
          {position > 0 && (
            <Button asChild variant="outline" className="h-11">
              <StepLink step={steps[position - 1]} onOpen={onOpen}>
                Voltar
              </StepLink>
            </Button>
          )}
          <Button asChild variant="ghost" className="h-11">
            <Link href="/">Fazer depois</Link>
          </Button>
        </div>
      </fieldset>
    </form>
  );
}

function StaleVersion({ onReload }: { onReload: () => Promise<void> }) {
  const [reloading, setReloading] = useState(false);
  return (
    <>
      <p>{staleVersion}</p>
      <Button
        variant="outline"
        type="button"
        className="mt-2 h-11 text-foreground aria-disabled:opacity-50 md:h-9"
        aria-disabled={reloading}
        onClick={async () => {
          if (reloading) return;
          setReloading(true);
          await onReload();
          setReloading(false);
        }}
      >
        {reloading ? "Recarregando…" : "Recarregar"}
      </Button>
    </>
  );
}
