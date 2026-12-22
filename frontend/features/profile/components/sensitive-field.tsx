"use client";

import { useId, useLayoutEffect, useState } from "react";
import { formatDocument } from "@/components/shared/document-number";
import { actionForbidden, tooManyAttempts } from "@/components/shared/messages";
import { formatPhone } from "@/components/shared/phone-field";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { useReveal, type Masked, type RevealedField } from "../api/use-profile";
import { FieldProblem } from "./field-problem";

const accountTypes: Record<string, string> = { checking: "Conta corrente", savings: "Conta poupança" };

export const auditedNote = "Cada consulta fica registrada na auditoria.";

function readable(field: RevealedField, type: string | null | undefined, value: string) {
  if (type === "cpf" || type === "cnpj") return formatDocument(type, value);
  if (type === "phone") return formatPhone(value);
  if (field === "bank_account_type") return accountTypes[value] ?? value;
  return value;
}

function masked({ type, ending }: Masked) {
  if (!ending) return "••••••";
  if (type === "cpf") return `•••.•••.•••-${ending}`;
  if (type === "cnpj") return `••.•••.•••/••••-${ending}`;
  return `••••${ending}`;
}

export function revealFailure(error: Error | null) {
  if (error instanceof ApiError && error.status === 403) return actionForbidden;
  if (error instanceof ApiError && error.status === 429) return tooManyAttempts(error.retryAfter);
  return "Não foi possível mostrar. Tente de novo.";
}

export function SensitiveField({
  label,
  field,
  saved,
  editing,
  onEdit,
  onCancel,
  help,
  children,
}: {
  label: string;
  field: RevealedField;
  saved: Masked | null | undefined;
  editing: boolean;
  onEdit: () => void;
  onCancel: () => void;
  help?: string;
  children: (autoFocus: boolean) => React.ReactNode;
}) {
  const id = useId();
  const [returning, setReturning] = useState(false);
  const { data: value, error, isPending, mutate, reset } = useReveal();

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
        <p aria-live="polite" className="min-w-32 flex-1 wrap-anywhere tabular-nums">
          {shown ? (
            readable(field, saved.type, value)
          ) : (
            <>
              <span aria-hidden>{masked(saved)}</span>
              <span className="sr-only">{saved.ending ? `terminado em ${saved.ending}` : "valor oculto"}</span>
            </>
          )}
        </p>
        <div className="flex gap-2">
          <Button
            variant="outline"
            type="button"
            className="h-11 aria-disabled:opacity-50 md:h-9"
            aria-disabled={isPending}
            onClick={() => {
              if (isPending) return;
              if (shown) reset();
              else mutate(field);
            }}
          >
            {shown ? "Ocultar" : "Mostrar"}
            {" "}<span className="sr-only">{label}</span>
          </Button>
          <Button
            variant="outline"
            type="button"
            name={field}
            className="h-11 md:h-9"
            autoFocus={returning}
            onClick={() => {
              reset();
              onEdit();
            }}
          >
            Alterar{" "}<span className="sr-only">{label}</span>
          </Button>
        </div>
      </div>
      {error && <FieldProblem>{revealFailure(error)}</FieldProblem>}
      <p className="text-sm text-muted-foreground">{auditedNote}</p>
      {help && <p className="text-sm text-muted-foreground">{help}</p>}
    </div>
  );
}
