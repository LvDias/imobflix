"use client";

import Link from "next/link";
import { useEffectEvent, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { get, type FieldValues, type Path, type UseFormReturn } from "react-hook-form";
import { failureText, focusOnMount, isTermsOutdated, maybeDone } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { staleVersion } from "@/components/shared/messages";
import { SubmitButton } from "@/components/shared/submit-button";
import { TermsChanged, TermsRefusal } from "@/components/shared/terms-watch";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { useIsAskingCreciCheck, useSaveStep, type Profile, type StepChange } from "../api/use-profile";
import { lossOf } from "./creci-check";
import { LossQuestion, type HeldChange } from "./loss-question";
import { StepLink, type OpenStep } from "./step-link";
import { savedStep, steps, type StepKey } from "./steps";

// Draws nothing while the server has no AI for this account. The feature of the AI fills it, in `app/`.
export type ImproveText = React.ComponentType<{
  field: "presentation" | "experience";
  text: string;
  onChange: (text: string) => void;
}>;

export type StepProps = {
  improveText?: ImproveText;
  profile: Profile;
  onDirtyChange: (dirty: boolean) => void;
  onSaved: () => void;
  onReload: () => Promise<void>;
  onOpen: OpenStep;
};

const maybeOwnChange = "Estes dados já mudaram, talvez pelo seu próprio envio. Recarregue para ver o que ficou salvo.";

const subscribeNever = () => () => {};

function formPath(field: string) {
  return field.replace(/\[(\d+)\]/g, ".$1").replace(/^phones\.\d+$/, "$&.number");
}

export function StepForm<Values extends FieldValues>({
  step,
  form,
  change,
  compared = [],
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
  // The fields that our team compares in the check of the CRECI.
  compared?: Path<Values>[];
  children: React.ReactNode;
}) {
  const interactive = useSyncExternalStore(subscribeNever, () => true, () => false);
  const [version] = useState(() => savedStep(profile, step)?.version ?? 0);
  const { mutateAsync, isPending } = useSaveStep();
  const waitsForRequest = useIsAskingCreciCheck() && compared.length > 0;
  const [failure, setFailure] = useState<Error>();
  // The conflict of the next try may come from the one whose answer was lost.
  const [maybeOwn, setMaybeOwn] = useState(false);
  const [held, setHeld] = useState<HeldChange>();
  const saveRef = useRef<HTMLButtonElement>(null);
  const { isDirty, dirtyFields } = form.formState;
  const reportDirty = useEffectEvent(onDirtyChange);

  // As early as `useLeaveGuard`.
  useLayoutEffect(() => reportDirty(isDirty), [isDirty]);

  const position = steps.findIndex(({ key }) => key === step);
  const last = position === steps.length - 1;
  const saveLabel = last ? "Salvar e concluir" : "Salvar e continuar";

  async function save(values: Values) {
    setFailure(undefined);
    try {
      await mutateAsync(change(values, version));
    } catch (error) {
      if (!(error instanceof Error)) return;
      setMaybeOwn((before) => before || isUnconfirmed(error));
      const detail = error instanceof ApiError && error.status === 422 ? error.detail : undefined;
      const path = detail?.field && formPath(detail.field);
      if (path && get(form.getValues(), path) !== undefined) {
        form.setError(path as Path<Values>, { message: detail?.message }, { shouldFocus: true });
      } else setFailure(error);
      return;
    }
    onSaved();
  }

  const submit = form.handleSubmit((values) => {
    const loss = compared.some((name) => get(dirtyFields, name)) && lossOf(profile.creci_check);
    if (!loss) return save(values);
    setHeld({ ...loss, isOpen: true, go: () => void save(values) });
  });

  return (
    <form noValidate method="post" onSubmit={submit}>
      <fieldset disabled={!interactive} className="min-w-0 space-y-8">
        {failure && isTermsOutdated(failure) && <TermsRefusal />}
        {failure && !isTermsOutdated(failure) && (
          <div ref={focusOnMount} tabIndex={-1}>
            <FormAlert>
              {failure instanceof ApiError && failure.status === 409 ? (
                <StaleVersion text={maybeOwn ? maybeOwnChange : staleVersion} onReload={onReload} />
              ) : (
                isUnconfirmed(failure)
                  ? maybeDone(failure, "foi salvo", `toque de novo em ${saveLabel}: se já foi, a tela avisa`)
                  : failureText(failure)
              )}
            </FormAlert>
          </div>
        )}
        {children}
        <TermsChanged dirty={isDirty} />
        <div className="flex flex-col gap-3 md:flex-row">
          <div className="md:w-52">
            <SubmitButton
              ref={saveRef}
              pending={isPending || waitsForRequest}
              pendingLabel={isPending ? "Salvando…" : "Esperando o pedido…"}
            >
              {saveLabel}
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
      <LossQuestion held={held} onHeldChange={setHeld} fallbackFocus={saveRef} />
    </form>
  );
}

export function StaleVersion({ text, onReload }: { text: string; onReload: () => Promise<void> }) {
  const [reloading, setReloading] = useState(false);
  return (
    <>
      <p>{text}</p>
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
