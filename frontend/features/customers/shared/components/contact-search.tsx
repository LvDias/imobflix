"use client";

import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { UserRoundPlus } from "lucide-react";
import { useEffect, useId, useImperativeHandle, useLayoutEffect, useRef, useState } from "react";
import { FormField } from "@/components/shared/form-field";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { profileLabels, type ContactProfile } from "./contact-profiles";
import { useCanSeeDocuments } from "./identity-fields";
import { LoadFailure } from "./load-failure";
import { LoadingRows } from "./loading-rows";
import { searchRefusal, toContactQuery, type ContactQuery } from "./private-search";

export type FoundContact = { id: string; name: string; whatsapp: string; profiles: ContactProfile[] };
export type SearchContacts = (query: ContactQuery, signal: AbortSignal) => Promise<FoundContact[]>;

// What was typed in the search and goes along to the registration.
export type TypedPerson = { name: string; whatsapp: string };

function typedPerson(text: string, refused: boolean): TypedPerson {
  const nothing = { name: "", whatsapp: "" };
  // A document, whole or not, and an e-mail have no field there.
  if (refused || text.includes("@") || !("text" in toContactQuery(text))) return nothing;
  if (/\p{L}/u.test(text)) return { ...nothing, name: text };
  const digits = text.replace(/\D/g, "");
  if (/^\+[\d\s()-]+$/.test(text)) return { ...nothing, whatsapp: `+${digits}` };
  return /^\d{10,11}$/.test(digits) ? { ...nothing, whatsapp: `+55${digits}` } : nothing;
}

const maxResults = 5;
const rowClass =
  "flex min-h-11 w-full flex-col items-start justify-center rounded-md px-3 py-2 text-left hover:bg-accent hover:text-accent-foreground";

function resultText(count: number) {
  if (count === 0) return "Nenhum cliente encontrado.";
  return count === 1 ? "1 cliente encontrado." : `${count} clientes encontrados.`;
}

// A search read again may find someone: the focus then goes to the field, never to the top of the page.
function Nobody({ inputRef, children }: { inputRef: React.RefObject<HTMLInputElement | null>; children: React.ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const box = ref.current;
    const input = inputRef.current;
    return () => {
      if (box?.contains(document.activeElement)) input?.focus();
    };
  }, [inputRef]);
  return <div ref={ref}>{children}</div>;
}

export function ContactSearch({
  search,
  onPick,
  onCreate,
  participantIds = [],
  participantText = "Já participa",
  whenNobody,
  error,
  ref,
}: {
  search: SearchContacts;
  onPick: (contact: FoundContact) => void;
  onCreate?: (typed: TypedPerson) => void;
  participantIds?: string[];
  participantText?: string;
  whenNobody?: React.ReactNode;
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
  const refused = searchRefusal(wanted, canSeeDocuments);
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
        {refused}
        {searching && settled && query.isSuccess && resultText(query.data.length)}
      </p>
      {whenNobody && searching && text === wanted && !query.isPlaceholderData && query.data?.length === 0 && (
        <Nobody inputRef={inputRef}>{whenNobody}</Nobody>
      )}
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
      {searching && !query.isError && results && results.length > 0 && (
        <ul aria-label="Clientes encontrados" aria-busy={!settled} className="divide-y rounded-md border">
          {results.map((contact) => (
            <li key={contact.id}>
              <ContactRow
                contact={contact}
                participant={participantIds.includes(contact.id) ? participantText : undefined}
                onPick={() => onPick(contact)}
              />
            </li>
          ))}
        </ul>
      )}
      {onCreate && (
        <Button
          variant="outline"
          type="button"
          className="h-11 md:h-9"
          onClick={() => onCreate(typedPerson(wanted, Boolean(refused)))}
        >
          <UserRoundPlus aria-hidden />
          Cadastrar novo cliente
        </Button>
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
  participant?: string;
  onPick: () => void;
}) {
  const profile = profiles[0] && profileLabels[profiles[0]];
  const details = [formatInternationalPhone(whatsapp), participant ?? profile].filter(Boolean);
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
