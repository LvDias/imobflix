"use client";

import { cn } from "cn";
import { ChevronDown, CircleCheck, ListTodo } from "lucide-react";
import Link from "next/link";
import { useId, useState } from "react";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { isRestricted, RestrictedData } from "@/features/customers/shared/components/restricted-data";
import type { Deal } from "../api/use-deal";
import { askBefore, countMissing, dealFieldLabels, personFieldLabel } from "./missing";

type Missing = NonNullable<Deal["missing"]>;
type DealField = Missing["deal"][number];

const itemClass = "inline-flex min-h-11 items-center gap-1 text-left text-primary underline md:min-h-6";
const capitalize = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

export function MissingSection({
  id,
  title,
  missing,
  parties,
  near,
  onSolve,
  onShowParties,
}: {
  id: string;
  title: string;
  missing: Missing;
  parties: Deal["parties"];
  near: boolean;
  onSolve: (field: DealField, opener: HTMLElement) => void;
  onShowParties: () => void;
}) {
  const listId = useId();
  const [expanded, setExpanded] = useState(false);
  const count = countMissing(missing);
  const ask = near ? undefined : askBefore(missing.contacts);
  const countText = count === 1 ? "Falta 1 item para fechar" : `Faltam ${count} itens para fechar`;
  return (
    <section aria-labelledby={id}>
      <Card className={cn("gap-3 p-4", near && count > 0 && "border-l-[3px] border-l-warning")}>
        <h2 id={id} tabIndex={-1} className="flex items-center gap-2 text-base font-semibold">
          {near && count > 0 && <ListTodo className="size-4 shrink-0 text-warning" aria-hidden />}
          {title}
        </h2>
        {count === 0 && (
          <p className="flex items-center gap-2 text-sm">
            <CircleCheck className="size-4 shrink-0 text-success" aria-hidden />
            Tudo pronto para fechar.
          </p>
        )}
        {ask && <p className="text-sm">{ask}</p>}
        {count > 0 && !near && (
          <Button
            variant="outline"
            className="h-11 w-fit md:h-9"
            aria-expanded={expanded}
            aria-controls={listId}
            onClick={() => setExpanded(!expanded)}
          >
            {countText}
            <ChevronDown className={expanded ? "rotate-180" : undefined} aria-hidden />
          </Button>
        )}
        {count > 0 && (
          <div id={listId} hidden={!near && !expanded}>
            <MissingList missing={missing} parties={parties} onSolve={onSolve} onShowParties={onShowParties} />
          </div>
        )}
      </Card>
    </section>
  );
}

function MissingList({
  missing: { contacts, deal },
  parties,
  onSolve,
  onShowParties,
}: {
  missing: Missing;
  parties: Deal["parties"];
  onSolve: (field: DealField, opener: HTMLElement) => void;
  onShowParties: () => void;
}) {
  const canSeeDocuments = useCanSeeDocuments();
  return (
    <ul className="space-y-3 text-sm">
      {contacts.map(({ contact_id, name, fields: missing }) => {
        const fields = missing.filter((field) => field !== "restricted");
        return (
          <li key={contact_id} className="space-y-1">
            <p className="font-semibold wrap-anywhere">{name}</p>
            {isRestricted(missing) && (
              <RestrictedData
                party={parties.find((party) => party.contact_id === contact_id)}
                onShowParties={onShowParties}
              />
            )}
            {fields.length > 0 && (
            <ul className="flex flex-wrap gap-x-4">
              {fields.map((field) => {
                const label = capitalize(personFieldLabel(field, fields));
                if (field !== "address" && !canSeeDocuments) {
                  return (
                    <li key={field} className="flex min-h-11 items-center md:min-h-6">
                      {label}
                    </li>
                  );
                }
                return (
                  <li key={field}>
                    <Link
                      href={`/clientes/${contact_id}#${field === "address" ? "endereco" : "documentos"}`}
                      className={itemClass}
                    >
                      {label} <span className="sr-only">de {name}</span>
                    </Link>
                  </li>
                );
              })}
            </ul>
            )}
            {!canSeeDocuments && fields.some((field) => field !== "address") && (
              <p className="text-muted-foreground">Peça a quem tem acesso aos documentos.</p>
            )}
          </li>
        );
      })}
      {deal.length > 0 && (
        <li className="space-y-1">
          <p className="font-semibold">Negócio</p>
          <ul className="flex flex-wrap gap-x-4">
            {deal.map((field) => (
              <li key={field}>
                <button type="button" className={itemClass} onClick={(event) => onSolve(field, event.currentTarget)}>
                  {capitalize(dealFieldLabels[field])}
                </button>
              </li>
            ))}
          </ul>
        </li>
      )}
    </ul>
  );
}
