"use client";

import { useMutation } from "@tanstack/react-query";
import { useLayoutEffect } from "react";
import { FieldProblem } from "@/components/shared/field-problem";
import { auditedNote, revealFailure } from "@/components/shared/sensitive-field";
import { Button } from "@/components/ui/button";
import { revealField } from "@/features/customers/shared/api/contact-record";
import { tooManyReveals } from "@/features/customers/shared/components/identity-fields";
import { revealKey, type ProtectedNumber } from "./fill-template";

export function ProtectedNumbers({
  numbers,
  revealed,
  onChange,
}: {
  numbers: ProtectedNumber[];
  revealed: Readonly<Record<string, string | undefined>>;
  onChange: (key: string, value: string | undefined) => void;
}) {
  return (
    <section aria-labelledby="dados-protegidos" className="space-y-2">
      <h3 id="dados-protegidos" className="text-sm font-semibold">
        Dados protegidos
      </h3>
      <p className="text-sm text-muted-foreground">Mostre só os que vão no texto. {auditedNote}</p>
      <ul className="divide-y">
        {numbers.map((number) => {
          const key = revealKey(number.contactId, number.key);
          return (
            <NumberRow
              key={key}
              number={number}
              isShown={revealed[key] !== undefined}
              onChange={(value) => onChange(key, value)}
            />
          );
        })}
      </ul>
    </section>
  );
}

function NumberRow({
  number: { contactId, key, label },
  isShown,
  onChange,
}: {
  number: ProtectedNumber;
  isShown: boolean;
  onChange: (value: string | undefined) => void;
}) {
  const { error, isPending, mutate, reset } = useMutation({
    networkMode: "always",
    gcTime: 0,
    mutationFn: revealField(contactId, key === "cpf" ? "document" : "rg"),
  });
  useLayoutEffect(() => reset, [reset]);

  return (
    <li className="space-y-2 py-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="min-w-0 flex-1 basis-40 wrap-anywhere">{label}</span>
        <Button
          type="button"
          variant="outline"
          className="h-11 aria-disabled:opacity-50 md:h-9"
          aria-disabled={isPending}
          onClick={() => {
            if (isPending) return;
            if (isShown) {
              reset();
              onChange(undefined);
              // A callback given here does not run after the sheet or the page is gone.
            } else mutate(undefined, { onSuccess: onChange });
          }}
        >
          {isShown ? "Ocultar" : "Mostrar"} <span className="sr-only">{label}</span>
        </Button>
      </div>
      {error && <FieldProblem>{revealFailure(error, tooManyReveals)}</FieldProblem>}
    </li>
  );
}
