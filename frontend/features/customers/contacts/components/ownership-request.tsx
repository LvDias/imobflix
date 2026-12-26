"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ArrowLeftRight } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { ConfirmDialog, useWhenClosed } from "@/components/shared/confirm-dialog";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { useRemovalLanding } from "@/components/shared/focus-next";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, isUnconfirmed, useLateFailure } from "@/components/shared/form-sheet";
import { lastingNotice, openRecordNotice } from "@/components/shared/lasting-notice";
import { useRowNote, useRows } from "@/components/shared/record-rows";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { shownElement } from "@/components/shared/shown-element";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { useAllMembers, useCurrentMember } from "@/features/customers/shared/api/use-members";
import type { Origin } from "@/features/customers/shared/api/use-ownership";
import { useRequestWrites, type RequestAction } from "@/features/customers/shared/api/use-ownership-requests";
import { useCanManagePrivacy } from "@/features/customers/shared/components/identity-fields";
import { sayingSheetsAreLost } from "@/features/customers/shared/api/erasure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import { MemberName, MemberNamesFailure } from "@/features/customers/shared/components/member-name";
import { customerOpenedBefore } from "@/features/customers/shared/components/opened-before";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { text } from "@/features/customers/shared/schemas/text";
import { ApiError } from "@/lib/api/client";
import { replaceDocument } from "@/lib/session";
import type { Contact } from "../api/use-contacts";
import { AcceptRequest, requestAlertId } from "./accept-request";
import { repeatedNoticeId } from "./repeated-notice";
import { RequestConsequences } from "./request-consequences";
import { SectionSheet } from "./section-form";

const noticeId = "pedido-aberto";
const changedText = "O cliente mudou. Confira e tente de novo.";
const changedWhileReading = "O cliente mudou. Leia de novo antes de aceitar.";
const requestOver = "Este pedido não vale mais.";
const recordLost = "Pedido aceito. O cliente agora é da imobiliária, e você não vê mais o cadastro.";
const whereToCheck = "Confira na ficha do cliente antes de repetir.";
const isConflict = (error: unknown) =>
  error instanceof ApiError && error.status === 409 && error.detail?.code !== "refused";

// The broker on one of the sides: who brought the customer or, when it is of the agency, the person in charge.
const brokerOf = (origin: Origin) => origin.owner_id ?? origin.assignee_id ?? undefined;

export function OwnershipRequestPart({
  contact,
  origin,
  headingRef,
}: {
  contact: Contact;
  origin: Origin;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
}) {
  const asking = useSheet(headingRef);
  const canManage = useCanManagePrivacy();
  const reader = useCurrentMember();
  const [failure, setFailure] = useState<Error | string>();
  // The request whose question is open: when it goes away underneath, the person is told.
  const [asked, setAsked] = useState<string>();
  const here = useRef(false);
  useEffect(() => {
    here.current = true;
    return () => {
      here.current = false;
    };
  }, []);
  const broker = brokerOf(origin);
  const request = origin.open_request;
  const rows = useRows();
  useRowNote(request && "Pedido em aberto", true);
  // A hidden alert takes no focus: the row opens together with it.
  function fail(next: Error | string | undefined) {
    setFailure(next);
    if (next && headingRef.current) rows?.toggle(headingRef.current.id, true);
  }
  if (asked && request?.id !== asked) {
    setAsked(undefined);
    setFailure(requestOver);
  }
  const canAsk = !contact.hold && (canManage || (broker !== undefined && broker === reader.id));
  return (
    <>
      {failure && (
        <div key={typeof failure === "string" ? failure : failure.message} id={requestAlertId} ref={focusOnMount} tabIndex={-1}>
          <FormAlert>
            {typeof failure === "string" ? failure : isConflict(failure) ? changedText : failureText(failure)}
            {request && origin.repeated?.length && failure instanceof ApiError && failure.detail?.code === "refused" ? (
              <Button
                variant="outline"
                className="mt-2 h-11 text-foreground md:h-9"
                onClick={() => document.getElementById(repeatedNoticeId)?.focus()}
              >
                Ver cadastro repetido
              </Button>
            ) : null}
          </FormAlert>
        </div>
      )}
      {request && (
        <RequestNotice
          key={request.id}
          contact={contact}
          origin={origin}
          request={request}
          broker={broker}
          headingRef={headingRef}
          here={here}
          onFailure={fail}
          onQuestion={(open) => {
            setAsked(open ? request.id : undefined);
            if (open) setFailure(undefined);
          }}
        />
      )}
      {!request && canAsk && !broker && (
        <p className="text-sm">Para passar o cliente a alguém da equipe, escolha antes o responsável.</p>
      )}
      {!request && canAsk && broker && (
        <Button
          variant="outline"
          className="h-11 w-full md:h-9 md:w-fit"
          onClick={(event) => {
            setFailure(undefined);
            asking.show(event.currentTarget);
          }}
        >
          Pedir mudança{" "}<span className="sr-only">de quem trouxe</span>
        </Button>
      )}
      <SectionSheet title="Mudar quem trouxe" contact={contact} {...asking.sheet}>
        {({ onSaved }) => (
          <AskForm
            contact={contact}
            origin={origin}
            onSaved={() => {
              asking.landOn(() => shownElement(`#${noticeId}`));
              onSaved();
            }}
          />
        )}
      </SectionSheet>
    </>
  );
}

const done: Record<RequestAction, string> = { accept: "aceito", refuse: "recusado", cancel: "cancelado" };

const asks: Record<RequestAction, string> = {
  accept: "Aceitar pedido",
  refuse: "Recusar pedido",
  cancel: "Cancelar pedido",
};

function RequestNotice({
  contact,
  origin,
  request,
  broker,
  headingRef,
  here,
  onFailure,
  onQuestion,
}: {
  contact: Contact;
  origin: Origin;
  request: NonNullable<Origin["open_request"]>;
  broker: string | undefined;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
  here: React.RefObject<boolean>;
  onFailure: (failure: Error | string | undefined) => void;
  onQuestion: (open: boolean) => void;
}) {
  const writes = useRequestWrites(contact.id);
  const router = useRouter();
  const [pending, setPending] = useState<RequestAction>();
  const landingRef = useRemovalLanding();
  const question = useWhenClosed();
  const name = broker && <MemberName id={broker} />;

  // A question closed by itself leaves the focus on the alert that says why.
  const returnRef = {
    get current() {
      return shownElement(`#${requestAlertId}`) ?? headingRef.current;
    },
  };

  // The question of accepting leaves the focus on the alert by itself.
  async function end(
    action: RequestAction,
    write: () => Promise<unknown>,
    { losesRecord = false, closed }: { losesRecord?: boolean; closed?: Promise<void> },
  ) {
    landingRef.current = headingRef.current;
    setPending(action);
    onFailure(undefined);
    try {
      await write();
      if (!losesRecord) {
        toast.success(`Pedido ${done[action]}.`);
        await writes.readAgain();
      } else if (here.current) {
        // A new document: nothing of the customer stays in memory, and no "not found" shows in between.
        replaceDocument("/clientes", sayingSheetsAreLost({ warning: recordLost }));
        return;
      } else {
        toast.warning(recordLost, lastingNotice);
        writes.forget();
      }
    } catch (error) {
      if (!(error instanceof Error)) return;
      const isLost = isUnconfirmed(error);
      if (isLost || (error instanceof ApiError && [403, 404, 409].includes(error.status))) await writes.readAgain();
      await closed;
      const unsure = `Não deu para confirmar se o pedido foi ${done[action]}.`;
      const elsewhere = (description: string) =>
        openRecordNotice(`${description} ${customerOpenedBefore}`.trim(), () => router.push(`/clientes/${contact.id}`));
      if (isLost && writes.isGone()) toast.error(`${unsure} Você não vê mais o cadastro deste cliente.`, lastingNotice);
      else if (here.current) onFailure(isLost ? `${unsure} ${whereToCheck}` : error);
      else if (isLost) toast.error(`${unsure} ${whereToCheck}`, elsewhere(""));
      else {
        toast.error(
          isConflict(error) ? changedText : failureText(error),
          elsewhere(`A resposta de “${asks[action]}” chegou depois que você saiu da página.`),
        );
      }
    }
    setPending(undefined);
  }

  const trigger = (action: RequestAction, label: string, busy: string) => (
    <Button
      variant="outline"
      className="h-11 w-full aria-disabled:opacity-50 md:h-9 md:w-auto"
      aria-disabled={Boolean(pending)}
      onClick={(event) => {
        if (pending) event.preventDefault();
      }}
    >
      {pending === action ? busy : label}
    </Button>
  );

  return (
    <Alert role="note">
      <ArrowLeftRight aria-hidden />
      <AlertDescription className="w-full max-w-none min-w-0 justify-items-stretch gap-3 text-foreground">
        <h3 id={noticeId} tabIndex={-1} className="font-semibold wrap-anywhere">
          Pedido para passar o cliente para {request.to === "agency" ? "a imobiliária" : name}
        </h3>
        <p className="wrap-anywhere">
          <MemberName id={request.requested_by_id} /> pediu em {formatDay(localDateTime(request.created_at).date)}.
        </p>
        {request.reason && <p className="whitespace-pre-wrap wrap-anywhere">Motivo: {request.reason}</p>}
        {request.can_answer ? (
          <p>Nada muda até você responder.</p>
        ) : (
          <p className="wrap-anywhere">
            Esperando a resposta de {request.requested_by_id === broker ? "outro administrador ou do titular" : name}.
            Nada muda até lá.
          </p>
        )}
        <div className="flex flex-col gap-2 empty:hidden md:flex-row">
          {request.can_answer && (
            <AcceptRequest
              contact={contact}
              origin={origin}
              brokerId={broker}
              pending={Boolean(pending)}
              accepting={pending === "accept"}
              readVersion={writes.readVersion}
              onQuestion={onQuestion}
              onAccept={(version, losesRecord) =>
                void end("accept", () => writes.accept(request.id, version), { losesRecord })
              }
              onChanged={() => onFailure(changedWhileReading)}
              onUnread={onFailure}
              headingRef={headingRef}
            />
          )}
          {request.can_answer && (
            <ConfirmDialog
              trigger={trigger("refuse", "Recusar", "Recusando…")}
              title="Recusar o pedido?"
              description="Quem trouxe o cliente continua como está. Outro pedido pode ser feito depois."
              confirmLabel={asks.refuse}
              destructive={false}
              onConfirm={() => void end("refuse", () => writes.refuse(request.id), { closed: question.closed() })}
              onClosed={question.onClosed}
              onOpenChange={onQuestion}
              headingRef={returnRef}
            />
          )}
          {request.can_cancel && (
            <ConfirmDialog
              trigger={trigger("cancel", "Cancelar pedido", "Cancelando…")}
              title="Cancelar o pedido?"
              description="Quem trouxe o cliente continua como está."
              confirmLabel={asks.cancel}
              cancelLabel="Voltar"
              destructive={false}
              onConfirm={() => void end("cancel", () => writes.cancel(request.id), { closed: question.closed() })}
              onClosed={question.onClosed}
              onOpenChange={onQuestion}
              headingRef={returnRef}
            />
          )}
        </div>
      </AlertDescription>
    </Alert>
  );
}

const askSchema = z.object({ reason: text(500) });

function AskForm({ contact, origin, onSaved }: { contact: Contact; origin: Origin; onSaved: () => void }) {
  const { ask, readAgain } = useRequestWrites(contact.id);
  const { data: members, isPending } = useAllMembers();
  const topRef = useRef<HTMLDivElement>(null);
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure();
  const form = useForm({ resolver: zodResolver(askSchema), defaultValues: { reason: "" } });
  const { errors, isDirty, isSubmitting } = form.formState;
  const brokerId = brokerOf(origin);
  const broker = members?.find(({ id }) => id === brokerId);

  const submit = form.handleSubmit(async ({ reason }) => {
    setFailure(undefined);
    try {
      await ask(reason);
    } catch (error) {
      if (error instanceof ApiError && [403, 404, 409].includes(error.status)) void readAgain();
      if (!saidLate(error) && !showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    toast.success("Pedido enviado.");
    onSaved();
  });

  return (
    <div ref={topRef} tabIndex={-1}>
      {isPending && <LoadingRows rows={3} />}
      <MemberNamesFailure focusTitle={() => topRef.current?.focus()} />
      {members && (
        <form noValidate className="space-y-6" onSubmit={submit}>
          {failure &&
            (isConflict(failure) ? (
              <div ref={focusOnMount} data-slot="save-failure" tabIndex={-1}>
                <FormAlert>{changedText}</FormAlert>
              </div>
            ) : (
              <SaveFailure error={failure} />
            ))}
          <div className="space-y-3 text-sm wrap-anywhere">
            <p>
              Pedido: passar {contact.name} para{" "}
              {origin.ownership === "broker" || !brokerId ? "a imobiliária" : <MemberName id={brokerId} />}.
            </p>
            <p>Nada muda até a outra parte aceitar.</p>
            {broker && (
              <>
                <p>Se o pedido for aceito:</p>
                <RequestConsequences origin={origin} broker={broker} />
              </>
            )}
          </div>
          <FormField
            label="Motivo (opcional)"
            help="Não escreva dados do cliente, como CPF, telefone ou renda. O titular, os administradores e o corretor do pedido leem o motivo, e ele sai na exportação dos dados do cliente."
            error={errors.reason?.message}
          >
            {(field) => <Textarea {...field} {...form.register("reason")} />}
          </FormField>
          <FormSheetFooter dirty={isDirty} pending={isSubmitting} pendingLabel="Enviando…">
            Enviar pedido
          </FormSheetFooter>
        </form>
      )}
    </div>
  );
}
