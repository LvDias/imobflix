"use client";

import { Users } from "lucide-react";
import Link from "next/link";
import { documentLabels } from "@/components/shared/document-number";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { MemberName, MemberNamesFailure } from "@/features/customers/shared/components/member-name";
import type { Person } from "@/features/customers/shared/components/privacy-slots";
import type { Contact } from "../api/use-contacts";
import { taxDocumentType } from "./data-forms";

export const repeatedNoticeId = "cadastro-repetido";

export function RepeatedNotice({
  contact,
  onMerge,
}: {
  contact: Contact;
  onMerge?: (other: Person, opener: HTMLElement) => void;
}) {
  const { origin } = contact;
  if (!origin?.repeated?.length) return null;
  const sameOrigin = (ownerId: string | null | undefined) => (ownerId ?? null) === (origin.owner_id ?? null);
  return (
    <Alert role="note">
      <Users aria-hidden />
      <AlertDescription className="w-full min-w-0 justify-items-stretch gap-3 text-foreground">
        <h2 id={repeatedNoticeId} tabIndex={-1} className="font-semibold">
          Cadastro repetido
        </h2>
        <p>Este {documentLabels[taxDocumentType(contact)]} também está em:</p>
        <MemberNamesFailure />
        <ul className="space-y-3">
          {origin.repeated.map(({ id, name, owner_id, assignee_id }) => (
            <li key={id} className="flex flex-col items-start gap-2 md:flex-row md:items-center md:justify-between">
              <div className="min-w-0">
                <Link href={`/clientes/${id}`} className="text-primary underline wrap-anywhere">
                  {name}
                </Link>
                <p className="wrap-anywhere">{owner_id ? <>Quem trouxe: <MemberName id={owner_id} /></> : "Da imobiliária"}</p>
                <p className="wrap-anywhere">
                  {assignee_id ? <>Responsável: <MemberName id={assignee_id} /></> : "Sem responsável"}
                </p>
              </div>
              {onMerge && sameOrigin(owner_id) && (
                <Button
                  variant="outline"
                  className="h-11 shrink-0 md:h-9"
                  onClick={(event) => onMerge({ id, name }, event.currentTarget)}
                >
                  Unir cadastros{" "}<span className="sr-only">com {name}</span>
                </Button>
              )}
            </li>
          ))}
        </ul>
        {!origin.repeated.every(({ owner_id }) => sameOrigin(owner_id)) && (
          <p>Cadastros de origens diferentes não podem ser unidos. Cada um continua com quem trouxe.</p>
        )}
      </AlertDescription>
    </Alert>
  );
}
