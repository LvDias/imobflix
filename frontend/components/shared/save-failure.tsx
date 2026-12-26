import { useMutation } from "@tanstack/react-query";
import { useEffect, useEffectEvent, useId, useLayoutEffect, useRef, useState } from "react";
import type { FieldValues, Path, UseFormReturn } from "react-hook-form";
import { failureText, focusOnMount, isStale, isTermsOutdated, maybeDone } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { isUnconfirmed } from "@/components/shared/form-sheet";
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

const told = new WeakSet<Error>();

export function SaveFailure({
  error,
  staleText = staleVersion,
  unconfirmed,
  onReload,
  keepsTyped = false,
  children,
}: {
  error: Error;
  staleText?: string;
  // What to say after a lost answer, as in `useLateFailure`. False when the form saves nothing.
  unconfirmed?: string | false;
  // The form puts what was typed back over what it reads again. A sentence, when that is only a part.
  keepsTyped?: boolean | string;
  onReload?: () => Promise<unknown>;
  children?: React.ReactNode;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [wasTold] = useState(() => told.has(error));
  // Also when Next shows the page again, after it says where the focus goes. Drawn in another place, as when a deal changes
  // its group, it leaves the focus where the person is.
  const isFocusLost = useRef(false);
  // Before a sheet takes the focus that was on what this one replaces.
  useLayoutEffect(() => {
    isFocusLost.current = document.activeElement === document.body;
  }, []);
  const sayOnMount = useEffectEvent(() => {
    told.add(error);
    if (!wasTold || isFocusLost.current) focusOnMount(ref.current);
  });
  useEffect(() => sayOnMount(), []);
  if (isTermsOutdated(error)) return <TermsRefusal />;
  return (
    <div ref={ref} data-slot="save-failure" tabIndex={-1}>
      <FormAlert>
        {isStale(error) && onReload ? (
          <StaleVersion text={staleText} onReload={onReload} keepsTyped={keepsTyped} />
        ) : unconfirmed !== false && isUnconfirmed(error) ? (
          (unconfirmed ?? maybeDone(error, "foi salvo", "confira antes de repetir"))
        ) : (
          failureText(error)
        )}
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
  keepsTyped: boolean | string;
}) {
  const id = useId();
  const { isError, isPending, mutate } = useMutation({ networkMode: "always", mutationFn: onReload });
  return (
    <>
      <p>{text}</p>
      <p id={id}>
        {typeof keepsTyped === "string"
          ? keepsTyped
          : keepsTyped
            ? "O que você digitou continua aqui."
            : "O que você digitou será perdido."}
      </p>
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
