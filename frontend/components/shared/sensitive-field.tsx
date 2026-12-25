"use client";

import { useMutation } from "@tanstack/react-query";
import { useId, useLayoutEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { formatDocument } from "./document-number";
import { isTermsOutdated } from "./failure-text";
import { FieldProblem } from "./field-problem";
import { actionForbidden, termsWaiting, tooManyAttempts } from "./messages";
import { formatPhone } from "./phone-field";

type Masked = components["schemas"]["MaskedDto"];

export const auditedNote = "Cada consulta fica registrada na auditoria.";

function readable(type: string | null | undefined, value: string) {
  if (type === "cpf" || type === "cnpj") return formatDocument(type, value);
  if (type === "phone") return formatPhone(value);
  return value;
}

function masked({ type, ending }: Masked) {
  if (!ending) return "••••••";
  if (type === "cpf") return `•••.•••.•••-${ending}`;
  if (type === "cnpj") return `••.•••.•••/••••-${ending}`;
  return `••••${ending}`;
}

export function revealFailure(error: Error | null, tooMany = tooManyAttempts) {
  if (isTermsOutdated(error)) return termsWaiting;
  if (error instanceof ApiError && error.status === 403) return actionForbidden;
  if (error instanceof ApiError && error.status === 429) return tooMany(error.retryAfter);
  return "Não foi possível mostrar. Tente de novo.";
}

export function MaskedValue({ saved }: { saved: Masked }) {
  return (
    <>
      <span aria-hidden>{masked(saved)}</span>
      <span className="sr-only">{saved.ending ? `terminado em ${saved.ending}` : "valor oculto"}</span>
    </>
  );
}

type SensitiveFieldProps = {
  label: string;
  name: string;
  reveal: () => Promise<string>;
  saved: Masked | null | undefined;
  editing: boolean;
  // Without it, the value can only be read.
  onEdit?: (opener: HTMLElement) => void;
  onCancel: () => void;
  help?: string;
  tooManyReveals?: (retryAfterSeconds?: number) => string;
  children: (autoFocus: boolean) => React.ReactNode;
};

export function SensitiveField({ recordId, ...props }: SensitiveFieldProps & { recordId: string }) {
  return <RecordField key={recordId} {...props} />;
}

function RecordField({
  label,
  name,
  reveal,
  saved,
  editing,
  onEdit,
  onCancel,
  help,
  tooManyReveals,
  children,
}: SensitiveFieldProps) {
  const id = useId();
  const [returning, setReturning] = useState(false);
  const { data: value, error, isPending, mutate, reset } = useMutation({
    networkMode: "always",
    gcTime: 0,
    mutationFn: reveal,
  });

  useLayoutEffect(() => reset, [reset]);

  if (!saved) return children(false);
  if (editing) {
    return (
      <div className="space-y-2">
        {children(true)}
        <p className="text-sm text-muted-foreground">
          Se você salvar em branco, o dado atual será apagado. Para manter, use Cancelar.
        </p>
        <Button
          variant="outline"
          type="button"
          className="h-11 md:h-9"
          onClick={() => {
            setReturning(true);
            onCancel();
          }}
        >
          Cancelar{" "}<span className="sr-only">a alteração de {label}</span>
        </Button>
      </div>
    );
  }

  const shown = value !== undefined;
  return (
    <div role="group" aria-labelledby={id} className="space-y-2">
      <p id={id} className="text-sm font-semibold">
        {label}
      </p>
      <div className="flex flex-wrap items-center gap-2">
        <p aria-live="polite" data-revealed={shown || undefined} className="min-w-32 flex-1 wrap-anywhere tabular-nums">
          {shown ? readable(saved.type, value) : <MaskedValue saved={saved} />}
        </p>
        <div className="flex flex-wrap gap-2">
          <Button
            variant="outline"
            type="button"
            className="h-11 aria-disabled:opacity-50 md:h-9"
            aria-disabled={isPending}
            onClick={() => {
              if (isPending) return;
              if (shown) reset();
              else mutate();
            }}
          >
            {shown ? "Ocultar" : "Mostrar"}
            {" "}<span className="sr-only">{label}</span>
          </Button>
          {onEdit && (
            <Button
              variant="outline"
              type="button"
              name={name}
              className="h-11 md:h-9"
              autoFocus={returning}
              onClick={(event) => {
                reset();
                onEdit(event.currentTarget);
              }}
            >
              Alterar{" "}<span className="sr-only">{label}</span>
            </Button>
          )}
        </div>
      </div>
      {error && <FieldProblem>{revealFailure(error, tooManyReveals)}</FieldProblem>}
      <p className="text-sm text-muted-foreground">{auditedNote}</p>
      {help && <p className="text-sm text-muted-foreground">{help}</p>}
    </div>
  );
}
