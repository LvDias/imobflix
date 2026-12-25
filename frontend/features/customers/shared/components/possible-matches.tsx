"use client";

import { useId, useRef, useState } from "react";
import { focusOnMount, maybeDone } from "@/components/shared/failure-text";
import { beforeSending } from "@/components/shared/form-sheet";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import { mayBeSaved } from "@/components/shared/text-loss";
import { Button } from "@/components/ui/button";

const reasonLabels = { whatsapp: "Mesmo WhatsApp", email: "Mesmo e-mail", name: "Nome parecido" };

export type PossibleMatch = {
  id: string;
  name: string;
  whatsapp: string;
  email?: string | null;
  reasons: (keyof typeof reasonLabels)[];
};

export const dealMayExist = "pode já ter sido criado. Confira em Negócios antes de continuar.";

// For the forms that look for a repeated person again after a lost answer.
export const maybeCustomer = (error: unknown, button = "Salvar") =>
  maybeDone(
    error,
    "o cliente foi cadastrado",
    `toque de novo em ${button}: se ele já estiver em Clientes, você verá o cadastro antes`,
  );

// Once the form is gone there is no button to press again.
export const maybeCustomerLate = mayBeSaved("Novo cliente", "Confira em Clientes antes de repetir.");

export function usePossibleMatches<Person>(find: (person: Person) => Promise<PossibleMatch[]>) {
  const [matches, setMatches] = useState<PossibleMatch[]>([]);
  const lastCheck = useRef(0);
  return {
    matches,
    clear() {
      lastCheck.current++;
      setMatches([]);
    },
    async isNew(person: Person) {
      const check = ++lastCheck.current;
      const found = await beforeSending(find(person));
      if (check !== lastCheck.current) return false;
      setMatches(found.slice(0, 5));
      return found.length === 0;
    },
  };
}

export function PossibleMatches({
  matches,
  pending,
  notice,
  onUse,
  onCreateAnyway,
}: {
  matches: PossibleMatch[];
  pending: boolean;
  notice?: string;
  onUse: (match: PossibleMatch) => void;
  onCreateAnyway: () => void;
}) {
  const id = useId();
  if (matches.length === 0) return null;
  return (
    <section aria-labelledby={id} className="space-y-3 rounded-lg border p-4">
      <h3 id={id} ref={focusOnMount} tabIndex={-1} aria-describedby={notice && `${id}-notice`} className="text-base font-semibold">
        Esta pessoa já está cadastrada?
      </h3>
      {notice && (
        <p id={`${id}-notice`} className="text-sm">
          {notice}
        </p>
      )}
      <ul className="divide-y">
        {matches.map((match) => (
          <li key={match.id} className="flex flex-col gap-2 py-3 first:pt-0">
            <div className="min-w-0 text-sm">
              <p className="font-semibold wrap-anywhere">{match.name}</p>
              <p className="tabular-nums">{formatInternationalPhone(match.whatsapp)}</p>
              {match.email && <p className="wrap-anywhere">{match.email}</p>}
              <p className="text-muted-foreground">{match.reasons.map((reason) => reasonLabels[reason]).join(" · ")}</p>
            </div>
            <Button
              type="button"
              className="h-11 w-full aria-disabled:opacity-50 md:h-9"
              aria-disabled={pending}
              onClick={() => {
                if (!pending) onUse(match);
              }}
            >
              Usar este cadastro<span className="sr-only">: {match.name}</span>
            </Button>
          </li>
        ))}
      </ul>
      <Button
        variant="outline"
        type="button"
        className="h-auto min-h-11 w-full whitespace-normal aria-disabled:opacity-50"
        aria-disabled={pending}
        onClick={() => {
          if (!pending) onCreateAnyway();
        }}
      >
        É outra pessoa: cadastrar mesmo assim
      </Button>
    </section>
  );
}
