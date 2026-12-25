"use client";

import Link from "next/link";
import { useId, useLayoutEffect, useRef } from "react";
import { CopyButton } from "@/components/shared/copy-button";
import { documentLabels } from "@/components/shared/document-number";
import { focusNext } from "@/components/shared/focus-next";
import { SaveFailure } from "@/components/shared/save-failure";
import { shownElement } from "@/components/shared/shown-element";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { useArrival, useMarkArrival, type Arrival } from "@/features/customers/shared/api/use-arrival";
import { useAllMembers } from "@/features/customers/shared/api/use-members";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import type { Person } from "@/features/customers/shared/components/privacy-slots";
import { useCurrentUser } from "@/lib/session";
import type { Contact } from "../api/use-contacts";
import { dataName } from "./changed-by-others";
import { taxDocumentType } from "./data-forms";

const day = (instant: string) => formatDay(localDateTime(instant).date);
const buttonClass = "h-11 w-full aria-disabled:opacity-50 md:h-9 md:w-fit";

// Who arrived is the customer of the owner of the account, also when somebody else opens the record.
function useBrokerName() {
  const { data: user } = useCurrentUser();
  const isOwner = user?.workspace?.role === "owner";
  const { data: members } = useAllMembers(Boolean(user) && !isOwner);
  return isOwner ? user?.name : members?.find(({ role }) => role === "owner")?.name;
}

function messageTo({ contact_type, name }: Contact, broker: string) {
  const called = contact_type === "company" ? name : name.trim().split(/\s+/)[0];
  return `Olá, ${called}! Aqui é ${broker}. Saí da imobiliária e continuo cuidando do seu atendimento. Os seus dados de cadastro agora estão comigo. Se quiser corrigir ou apagar algum dado, é só responder esta mensagem.`;
}

const filesNotFound = (count: number) =>
  count === 1 ? "Um arquivo não foi encontrado." : `${count} arquivos não foram encontrados.`;

type Props = { contact: Contact; onMerge?: (other: Person, opener: HTMLElement) => void };

// Loading or failing says nothing: almost nobody arrived, and the record must stay as it is for the others.
export function ArrivalCard(props: Props) {
  const { data: arrival } = useArrival(props.contact.id);
  return arrival ? <Arrived {...props} arrival={arrival} /> : null;
}

function Arrived({ contact, arrival, onMerge }: Props & { arrival: Arrival }) {
  const id = useId();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const toldRef = useRef<HTMLParagraphElement>(null);
  const { data: user } = useCurrentUser();
  const canWrite = user?.workspace?.permissions.includes("customer:write");
  const broker = useBrokerName();
  const { mutate, isPending, variables, error } = useMarkArrival(contact.id);
  const { told_at, reviewed_at } = arrival;
  const marked = useRef<"told" | "reviewed">(undefined);
  // The query redraws after the mutation succeeds, so this waits for the day and not for the answer. Whatever had the
  // focus may be gone with the step; who went somewhere that is still there stays.
  useLayoutEffect(() => {
    const step = marked.current;
    if (!step || !(step === "told" ? told_at : reviewed_at)) return;
    marked.current = undefined;
    focusNext(null, (step === "told" ? toldRef : headingRef).current);
  }, [told_at, reviewed_at]);
  const text = broker && messageTo(contact, broker);

  function mark(step: "told" | "reviewed") {
    if (isPending) return;
    marked.current = step;
    mutate(step);
  }

  return (
    <section aria-labelledby={id}>
      <Card className="gap-4 p-4 text-sm">
        <div className="space-y-1">
          <h2 id={id} ref={headingRef} tabIndex={-1} className="text-base font-semibold">
            Este cliente chegou de uma imobiliária
          </h2>
          <p className="text-muted-foreground">Em {day(arrival.arrived_at)}.</p>
        </div>
        {error && <SaveFailure key={variables} error={error} />}
        <ul className="space-y-4 wrap-anywhere">
          <li className="space-y-3">
            <p ref={toldRef} tabIndex={-1}>
              {told_at ? (
                `Avisado em ${day(told_at)}.`
              ) : (
                <>
                  <strong className="font-semibold">Avise o cliente</strong> que os dados dele agora estão com você.
                </>
              )}
            </p>
            {!told_at && text && <p className="rounded-md bg-muted px-3 py-2">{text}</p>}
            {!told_at && (
              <div className="flex flex-col gap-2 md:flex-row md:flex-wrap md:items-center">
                {text && contact.whatsapp && (
                  <Button asChild className={buttonClass}>
                    <a
                      href={`https://wa.me/${contact.whatsapp.replace(/\D/g, "")}?text=${encodeURIComponent(text)}`}
                      target="_blank"
                      rel="noopener noreferrer"
                    >
                      Escrever no WhatsApp
                      <span className="sr-only"> (abre em nova aba)</span>
                    </a>
                  </Button>
                )}
                {text && <CopyButton text={text}>Copiar texto</CopyButton>}
                {canWrite && (
                  <Button variant="outline" className={buttonClass} aria-disabled={isPending} onClick={() => mark("told")}>
                    {isPending && variables === "told" ? "Salvando…" : "Já avisei"}
                  </Button>
                )}
              </div>
            )}
          </li>
          {!reviewed_at && <ToReview contact={contact} arrival={arrival} onMerge={onMerge} />}
        </ul>
        {!reviewed_at && canWrite && (
          <Button variant="outline" className={buttonClass} aria-disabled={isPending} onClick={() => mark("reviewed")}>
            {isPending && variables === "reviewed" ? "Salvando…" : "Já conferi"}
          </Button>
        )}
      </Card>
    </section>
  );
}

function ToReview({ contact, arrival, onMerge }: Props & { arrival: Arrival }) {
  const { same_document_as: same, missing_files: files, missing_files_count: count } = arrival;
  return (
    <>
      {arrival.changes.map(({ block, changed_on }) => (
        <li key={block}>
          A imobiliária alterou {dataName(block, contact)} em {formatDay(changed_on)}. Aqui está o valor que você tinha
          registrado. Confira com o cliente.
        </li>
      ))}
      {same && (
        <li className="space-y-2">
          <p>
            Este {documentLabels[taxDocumentType(contact)]} já está no cadastro de{" "}
            <Link href={`/clientes/${same.id}`} className="text-primary underline">
              {same.name}
            </Link>
            , na sua conta. Por isso ele não foi repetido aqui.
          </p>
          {onMerge && (
            <Button
              variant="outline"
              className={buttonClass}
              onClick={(event) => onMerge({ id: same.id, name: same.name }, event.currentTarget)}
            >
              Unir <span className="sr-only">com {same.name}</span>
            </Button>
          )}
        </li>
      )}
      {arrival.may_be_repeated && <li>Pode ser repetido.</li>}
      {/* Without customer:document the API sends only how many. */}
      {count > 0 && (
        <li className="space-y-1">
          {files.length > 0 ? (
            files.map((name, index) => <p key={index}>Arquivo não encontrado: {name}.</p>)
          ) : (
            <p>{filesNotFound(count)}</p>
          )}
          <p>Peça de novo ao cliente.</p>
        </li>
      )}
      {arrival.documents_waited_until && (
        <li>
          Os documentos foram apagados porque a conta não foi criada até {formatDay(arrival.documents_waited_until)}.
        </li>
      )}
      <li className="space-y-2">
        <p>A base legal chegou como “Procedimentos para contrato”. Confira se é essa.</p>
        <Button variant="outline" className={buttonClass} onClick={() => shownElement("#perfil")?.focus()}>
          Conferir <span className="sr-only">a base legal</span>
        </Button>
      </li>
      {arrival.files_may_name_others && (
        <li>Os documentos podem citar outra pessoa do negócio, que não veio. Confira antes de usar.</li>
      )}
    </>
  );
}
