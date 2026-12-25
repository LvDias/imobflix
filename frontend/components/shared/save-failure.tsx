import { useMutation } from "@tanstack/react-query";
import { useId } from "react";
import type { FieldValues, Path, UseFormReturn } from "react-hook-form";
import { failureText, focusOnMount, isTermsOutdated } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { staleVersion } from "@/components/shared/messages";
import { TermsRefusal } from "@/components/shared/terms-watch";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";

export function showFieldFailure<Values extends FieldValues>(
  form: Pick<UseFormReturn<Values>, "getValues" | "setError">,
  error: unknown,
  formNames: Record<string, string> = {},
) {
  if (!(error instanceof ApiError) || error.status !== 422) return false;
  const { field: apiField, message } = error.detail ?? {};
  const field = apiField && (formNames[apiField] ?? apiField);
  if (!field || !(field in form.getValues())) return false;
  form.setError(field as Path<Values>, { message }, { shouldFocus: true });
  return true;
}

export function SaveFailure({
  error,
  staleText = staleVersion,
  onReload,
  keepsTyped = false,
  children,
}: {
  error: Error;
  staleText?: string;
  // The form puts what was typed back over what it reads again.
  keepsTyped?: boolean;
  onReload?: () => Promise<unknown>;
  children?: React.ReactNode;
}) {
  if (isTermsOutdated(error)) return <TermsRefusal />;
  const stale = error instanceof ApiError && error.status === 409 && error.detail?.code !== "refused";
  return (
    <div ref={focusOnMount} tabIndex={-1}>
      <FormAlert>
        {stale && onReload ? <StaleVersion text={staleText} onReload={onReload} keepsTyped={keepsTyped} /> : failureText(error)}
        {children}
      </FormAlert>
    </div>
  );
}

function StaleVersion({
  text,
  onReload,
  keepsTyped,
}: {
  text: string;
  onReload: () => Promise<unknown>;
  keepsTyped: boolean;
}) {
  const id = useId();
  const { isError, isPending, mutate } = useMutation({ networkMode: "always", mutationFn: onReload });
  return (
    <>
      <p>{text}</p>
      <p id={id}>{keepsTyped ? "O que você digitou continua aqui." : "O que você digitou será perdido."}</p>
      <Button
        variant="outline"
        type="button"
        className="mt-2 h-11 text-foreground aria-disabled:opacity-50 md:h-9"
        aria-disabled={isPending}
        aria-describedby={id}
        onClick={() => {
          if (!isPending) mutate();
        }}
      >
        {isPending ? "Recarregando…" : "Recarregar"}
      </Button>
      <p role="status" className="empty:sr-only">
        {isError && "Não foi possível recarregar. Tente de novo."}
      </p>
    </>
  );
}
