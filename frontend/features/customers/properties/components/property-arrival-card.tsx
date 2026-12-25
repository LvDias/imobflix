"use client";

import { useId, useLayoutEffect, useRef } from "react";
import { focusNext } from "@/components/shared/focus-next";
import { SaveFailure } from "@/components/shared/save-failure";
import { shownElement } from "@/components/shared/shown-element";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { useCanChangeProperty } from "@/features/customers/shared/api/use-property-access";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import { useCurrentUser } from "@/lib/session";
import type { components } from "@/lib/api/schema";
import { usePropertyArrival, useReviewArrival, type PropertyArrival } from "../api/use-property-arrival";
import { usePropertyOwners } from "../api/use-property";

type Property = Pick<components["schemas"]["PropertyDto"], "id" | "version" | "listing" | "code" | "purpose">;

const buttonClass = "h-11 w-full aria-disabled:opacity-50 md:h-9 md:w-fit";

const authorizationTexts: Record<NonNullable<PropertyArrival["authorization"]>, string> = {
  ended_with_departure:
    "A autorização era da imobiliária e chegou encerrada no dia da sua saída. Para continuar, registre uma nova com o proprietário.",
  given_to_captor:
    "A autorização foi dada quando você estava na imobiliária. Confira com o proprietário se continua valendo.",
};

const fileNames: Record<string, string | undefined> = {
  authorization: "Autorização assinada",
  contract: "Contrato de locação",
  inspection: "Vistoria",
};

// Loading or failing says nothing: almost none arrived, and the record must stay as it is for the others.
export function PropertyArrivalCard({ property }: { property: Property }) {
  const { data: arrival } = usePropertyArrival(property.id);
  return arrival ? <Arrived property={property} arrival={arrival} /> : null;
}

function Arrived({ property, arrival }: { property: Property; arrival: PropertyArrival }) {
  const id = useId();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const canWrite = useCanChangeProperty(property);
  const { mutate, isPending, error } = useReviewArrival(property.id);
  const { reviewed_at } = arrival;
  const marked = useRef(false);
  // The button goes away with what was to check. Who went somewhere else stays there.
  useLayoutEffect(() => {
    if (!marked.current || !reviewed_at) return;
    marked.current = false;
    focusNext(null, headingRef.current);
  }, [reviewed_at]);

  return (
    <section aria-labelledby={id}>
      <Card className="gap-4 p-4 text-sm">
        <div className="space-y-1">
          <h2 id={id} ref={headingRef} tabIndex={-1} className="text-base font-semibold">
            Este imóvel chegou de uma imobiliária
          </h2>
          <p className="text-muted-foreground">Em {formatDay(localDateTime(arrival.arrived_at).date)}.</p>
        </div>
        {error && <SaveFailure error={error} />}
        {!reviewed_at && <ToReview property={property} arrival={arrival} />}
        {!reviewed_at && canWrite && (
          <Button
            variant="outline"
            className={buttonClass}
            aria-disabled={isPending}
            onClick={() => {
              if (isPending) return;
              marked.current = true;
              mutate();
            }}
          >
            {isPending ? "Salvando…" : "Já conferi"}
          </Button>
        )}
      </Card>
    </section>
  );
}

function ToReview({ property, arrival }: { property: Property; arrival: PropertyArrival }) {
  const canSeeCustomers = useCurrentUser().data?.workspace?.permissions.includes("customer:read");
  const { authorization, has_rental_without_party, missing_files, missing_files_count: missing } = arrival;
  return (
    <ul className="space-y-4 wrap-anywhere">
      <li>O código agora é {property.code}. As anotações internas não vieram.</li>
      <li>
        Título, descrição, legendas e nomes de arquivos vieram como estavam e podem citar outra pessoa. Confira antes de
        publicar.
      </li>
      {canSeeCustomers && <WithoutOwner property={property} />}
      {authorization && (
        <li className="space-y-2">
          <p>{authorizationTexts[authorization]}</p>
          <GoTo section="autorizacao">Ir para Autorização</GoTo>
        </li>
      )}
      {missing > 0 && (
        <li>
          {missing === 1 ? "1 arquivo não veio." : `${missing} arquivos não vieram.`} Peça de novo a quem assinou ou ao
          proprietário.
          {missing_files.length > 0 && (
            <ul className="list-disc pl-5">
              {missing_files.map((kind, index) => (
                <li key={index}>{fileNames[kind] ?? "Outro arquivo"}</li>
              ))}
            </ul>
          )}
        </li>
      )}
      {has_rental_without_party && (
        <li className="space-y-2">
          <p>Uma locação encerrada chegou sem os dados de uma das partes e sem os arquivos.</p>
          {/* The page has no such section in a property only for sale. */}
          {property.purpose !== "sale" && <GoTo section="locacao">Ir para Locação</GoTo>}
        </li>
      )}
    </ul>
  );
}

function WithoutOwner({ property }: { property: Property }) {
  const { data } = usePropertyOwners(property);
  if (data?.owners.length !== 0) return null;
  return (
    <li className="space-y-2">
      <p>O imóvel está sem proprietário.</p>
      <GoTo section="proprietarios">Ir para Proprietários</GoTo>
    </li>
  );
}

function GoTo({ section, children }: { section: string; children: string }) {
  return (
    <Button variant="outline" className={buttonClass} onClick={() => shownElement(`#${section}`)?.focus()}>
      {children}
    </Button>
  );
}
