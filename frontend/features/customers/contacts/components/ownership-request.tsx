"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ArrowLeftRight } from "lucide-react";
import { useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { useRemovalLanding } from "@/components/shared/focus-next";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { useAllMembers, useCurrentMember } from "@/features/customers/shared/api/use-members";
import { seesEverything, type Member, type Origin } from "@/features/customers/shared/api/use-ownership";
import { useRequestWrites } from "@/features/customers/shared/api/use-ownership-requests";
import { useCanManagePrivacy } from "@/features/customers/shared/components/identity-fields";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { MemberName, MemberNamesFailure } from "@/features/customers/shared/components/member-name";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { text } from "@/features/customers/shared/schemas/text";
import { ApiError } from "@/lib/api/client";
import type { Contact } from "../api/use-contacts";
import { SectionSheet } from "./section-form";

const noticeId = "pedido-aberto";
const changedText = "O cliente mudou. Confira e tente de novo.";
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
  const [failure, setFailure] = useState<Error>();
  const broker = brokerOf(origin);
  const request = origin.open_request;
  const canAsk = canManage || (broker !== undefined && broker === reader.id);
  return (
    <>
      {failure && (
        <div key={failure.message} ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{isConflict(failure) ? changedText : failureText(failure)}</FormAlert>
        </div>
      )}
      {request && (
        <RequestNotice
          key={request.id}
          contactId={contact.id}
          request={request}
          broker={broker}
          readerId={reader.id}
          headingRef={headingRef}
          onFailure={setFailure}
        />
      )}
      {!request && canManage && !broker && (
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
              asking.landOn(() => document.getElementById(noticeId));
              onSaved();
            }}
          />
        )}
      </SectionSheet>
    </>
  );
}

type Action = "refuse" | "cancel";
const done: Record<Action, string> = { refuse: "Pedido recusado.", cancel: "Pedido cancelado." };

function RequestNotice({
  contactId,
  request,
  broker,
  readerId,
  headingRef,
  onFailure,
}: {
  contactId: string;
  request: NonNullable<Origin["open_request"]>;
  broker: string | undefined;
  readerId: string | undefined;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
  onFailure: (failure: Error | undefined) => void;
}) {
  const writes = useRequestWrites(contactId);
  const [pending, setPending] = useState<Action>();
  const landingRef = useRemovalLanding();
  const name = broker && <MemberName id={broker} />;

  async function end(action: Action) {
    landingRef.current = headingRef.current;
    setPending(action);
    onFailure(undefined);
    try {
      await writes[action](request.id);
      toast.success(done[action]);
    } catch (error) {
      if (error instanceof ApiError && [403, 404, 409].includes(error.status)) await writes.readAgain();
      if (error instanceof Error) onFailure(error);
      setPending(undefined);
    }
  }

  const trigger = (action: Action, label: string, busy: string) => (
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
      <AlertDescription className="w-full min-w-0 justify-items-stretch gap-3 text-foreground">
        <h3 id={noticeId} tabIndex={-1} className="font-semibold wrap-anywhere">
          Pedido para passar o cliente para {request.to === "agency" ? "a imobiliária" : name}
        </h3>
        {request.can_answer ? (
          <p>Nada muda até você responder.</p>
        ) : (
          <p className="wrap-anywhere">
            Esperando a resposta de {request.can_cancel && broker === readerId ? "outro administrador ou do titular" : name}.
            Nada muda até lá.
          </p>
        )}
        <div className="flex flex-col gap-2 empty:hidden md:flex-row">
          {request.can_answer && (
            <ConfirmDialog
              trigger={trigger("refuse", "Recusar", "Recusando…")}
              title="Recusar o pedido?"
              description="Quem trouxe o cliente continua como está. Outro pedido pode ser feito depois."
              confirmLabel="Recusar pedido"
              destructive={false}
              onConfirm={() => void end("refuse")}
              headingRef={headingRef}
            />
          )}
          {request.can_cancel && (
            <ConfirmDialog
              trigger={trigger("cancel", "Cancelar pedido", "Cancelando…")}
              title="Cancelar o pedido?"
              description="Quem trouxe o cliente continua como está."
              confirmLabel="Cancelar pedido"
              cancelLabel="Voltar"
              destructive={false}
              onConfirm={() => void end("cancel")}
              headingRef={headingRef}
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
              <div ref={focusOnMount} tabIndex={-1}>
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

// Whoever brought the customer stops seeing it on giving it to the agency, unless in charge of it.
export const losesOnGiving = (origin: Origin, broker: Member) =>
  origin.ownership === "broker" && broker.id !== origin.assignee_id && !seesEverything(broker);

export function RequestConsequences({ origin, broker }: { origin: Origin; broker: Member }) {
  const { name, is_current_user: isReader } = broker;
  const items: React.ReactNode[] = [];
  if (origin.ownership === "agency") {
    if (isReader) {
      items.push(
        "Você passa a ser quem trouxe este cliente. Se sair da imobiliária, ele vai com você, pela regra que você aceitou.",
      );
    } else {
      items.push(
        `${name} passa a ser quem trouxe este cliente. Se sair da imobiliária, o cliente vai junto, pela regra da imobiliária.`,
        `Só ${name} vai poder remover o cliente e os negócios dele.`,
      );
    }
  } else {
    if (losesOnGiving(origin, broker)) {
      const inCharge = origin.assignee_id ? "Outra pessoa é a responsável por ele." : "Ninguém é responsável por ele.";
      items.push(
        isReader ? (
          <>
            <strong className="font-semibold">Você deixa de ver este cliente na hora.</strong> {inCharge} Você continua
            vendo os negócios de que cuida, mas perde os follow-ups sem negócio.
          </>
        ) : (
          <>
            <strong className="font-semibold">{name} deixa de ver este cliente na hora,</strong> porque não é responsável
            por ele. Continua vendo os negócios de que cuida, mas perde os follow-ups sem negócio.
          </>
        ),
      );
    } else if (broker.id === origin.assignee_id) {
      items.push(
        isReader
          ? "Você continua como responsável e continua vendo o cadastro."
          : `${name} continua como responsável.`,
      );
    }
    items.push(
      isReader
        ? "Os valores que você podia recuperar com “Voltar ao meu valor” são apagados."
        : `${name} não pode mais voltar aos valores que tinha preenchido.`,
      isReader
        ? "Se você sair da imobiliária, o cliente fica nela."
        : `Se ${name} sair da imobiliária, o cliente fica nela.`,
    );
  }
  return (
    <ul className="list-disc space-y-2 pl-5 text-sm wrap-anywhere">
      {items.map((item, index) => (
        <li key={index}>{item}</li>
      ))}
    </ul>
  );
}
