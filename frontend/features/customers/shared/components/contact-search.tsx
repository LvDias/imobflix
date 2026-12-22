"use client";

import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { UserRoundPlus } from "lucide-react";
import { useEffect, useId, useImperativeHandle, useRef, useState } from "react";
import { isValidDocument } from "@/components/shared/document-number";
import { FormField } from "@/components/shared/form-field";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import { Input } from "@/components/ui/input";
import { profileLabels, type ContactProfile } from "./contact-profiles";
import { useCanSeeDocuments } from "./identity-fields";
import { LoadFailure } from "./load-failure";
import { LoadingRows } from "./loading-rows";

export type FoundContact = { id: string; name: string; whatsapp: string; profiles: ContactProfile[] };
export type ContactQuery = { text: string } | { document: string } | { documentOrWhatsapp: string };
export type SearchContacts = (query: ContactQuery, signal: AbortSignal) => Promise<FoundContact[]>;

const maxResults = 5;
const rowClass =
  "flex min-h-11 w-full flex-col items-start justify-center rounded-md px-3 py-2 text-left hover:bg-accent hover:text-accent-foreground";

export function toContactQuery(text: string): ContactQuery {
  if (!isValidDocument("cpf", text) && !isValidDocument("cnpj", text)) return { text };
  const couldBePhone = !text.includes(".") && /^\d{2}9\d{8}$/.test(text.replace(/\D/g, ""));
  return couldBePhone ? { documentOrWhatsapp: text } : { document: text };
}

function resultText(count: number) {
  if (count === 0) return "Nenhum cliente encontrado.";
  return count === 1 ? "1 cliente encontrado." : `${count} clientes encontrados.`;
}

export function ContactSearch({
  search,
  onPick,
  onCreate,
  participantIds = [],
  error,
  ref,
}: {
  search: SearchContacts;
  onPick: (contact: FoundContact) => void;
  onCreate?: () => void;
  participantIds?: string[];
  error?: string;
  ref?: React.Ref<HTMLInputElement>;
}) {
  const id = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  const [typed, setTyped] = useState("");
  const [text, setText] = useState("");
  const wanted = typed.trim();
  const enough = [...wanted].length >= 2;
  const canSeeDocuments = useCanSeeDocuments();
  const refused = !canSeeDocuments && "document" in toContactQuery(wanted);
  const searching = enough && !refused;
  const query = useQuery({
    queryKey: ["customers", "contact-search", id, text],
    queryFn: ({ signal }) => search(toContactQuery(text), signal),
    enabled: searching && text === wanted,
    placeholderData: keepPreviousData,
    gcTime: 0,
  });
  const results = query.data?.slice(0, maxResults);
  const settled = text === wanted && !query.isFetching;

  useImperativeHandle<HTMLInputElement | null, HTMLInputElement | null>(ref, () => inputRef.current);

  useEffect(() => {
    const timer = setTimeout(() => setText(enough ? wanted : ""), 300);
    return () => clearTimeout(timer);
  }, [enough, wanted]);

  return (
    <div className="space-y-2">
      <FormField label="Buscar cliente" help="Digite pelo menos 2 letras ou números." error={error}>
        {(control) => (
          <Input
            {...control}
            ref={inputRef}
            type="search"
            autoComplete="off"
            value={typed}
            onChange={(event) => setTyped(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") event.preventDefault();
            }}
          />
        )}
      </FormField>
      <p role="status" className="text-sm text-muted-foreground empty:sr-only">
        {refused && "Você não pode buscar por CPF ou CNPJ. Use nome, WhatsApp ou e-mail."}
        {searching && settled && query.isSuccess && resultText(query.data.length)}
      </p>
      {searching && query.isError && (
        <LoadFailure
          retrying={query.isFetching}
          onRetry={() => {
            inputRef.current?.focus();
            void query.refetch();
          }}
        >
          Não foi possível buscar.
        </LoadFailure>
      )}
      {searching && !query.isError && !results && <LoadingRows />}
      {searching && !query.isError && results && (results.length > 0 || onCreate) && (
        <ul aria-label="Clientes encontrados" aria-busy={!settled} className="divide-y rounded-md border">
          {results.map((contact) => (
            <li key={contact.id}>
              <ContactRow
                contact={contact}
                participant={participantIds.includes(contact.id)}
                onPick={() => onPick(contact)}
              />
            </li>
          ))}
          {onCreate && (
            <li>
              <button type="button" className={rowClass} onClick={onCreate}>
                <span className="flex items-center gap-2 text-sm font-semibold">
                  <UserRoundPlus className="size-4" aria-hidden />
                  Cadastrar novo cliente
                </span>
              </button>
            </li>
          )}
        </ul>
      )}
    </div>
  );
}

function ContactRow({
  contact: { name, whatsapp, profiles },
  participant,
  onPick,
}: {
  contact: FoundContact;
  participant: boolean;
  onPick: () => void;
}) {
  const profile = profiles[0] && profileLabels[profiles[0]];
  const details = [formatInternationalPhone(whatsapp), participant ? "Já participa" : profile].filter(Boolean);
  const content = (
    <>
      <span className="font-semibold wrap-anywhere">{name}</span>{" "}
      <span className="text-sm text-muted-foreground tabular-nums">{details.join(" · ")}</span>
    </>
  );
  if (participant) return <div className="flex min-h-11 flex-col px-3 py-2">{content}</div>;
  return (
    <button type="button" className={rowClass} onClick={onPick}>
      {content}
    </button>
  );
}
