"use client";

import Link from "next/link";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { businessDate } from "@/components/shared/business-date";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { useIsInAgency } from "@/features/customers/shared/api/use-ownership";
import { formatDay } from "@/features/customers/shared/components/dates";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { useCustomerRequests, useMyDepartureWrites, type CustomerRequest } from "../api/use-record";
import { Section } from "./held-deals";
import { RequestSheet, type RequestAction } from "./request-sheet";
import { arrivedBeforeTerms, isInAgency, isOneItem, requestHeadingId, stillKept, unsureAnswer, whatIsErased, whoAsked } from "./request-texts";
import { titleRef } from "./title-ref";
import { UnsureFailure } from "./unsure-failure";
import { useFocusWhenAnswered } from "./use-focus-when-answered";

const buttonClass = "h-11 w-full aria-disabled:opacity-50 md:h-9 md:w-auto";
type Act = (action: RequestAction, opener: HTMLElement) => void;
export type Acting = { action: RequestAction; request: CustomerRequest; waitForAnswer: (waits: boolean) => void };

// What the customers who left with this person asked the agency for.
export function CustomerRequests({ departureId, hasProperties }: { departureId: string; hasProperties: boolean }) {
  const query = useCustomerRequests(departureId);
  const { sheet, show, landOn } = useSheet(titleRef);
  const [acting, setActing] = useState<Acting>();
  if (query.isPending) return <LoadingRows rows={2} />;
  if (query.error instanceof ApiError && query.error.status === 404) return null;
  const rows = query.data ?? [];
  if (rows.length === 0 && !query.isError) return null;
  return (
    <Section title="Pedidos de clientes">
      {query.isError && (
        <LoadFailure
          retrying={query.isFetching}
          onRetry={() => {
            titleRef.current?.focus();
            void query.refetch();
          }}
        >
          Não foi possível {query.data ? "atualizar" : "carregar"} os pedidos de clientes. Pode haver um com prazo.
        </LoadFailure>
      )}
      {rows.length > 0 && (
        <Card className="py-0">
          <ul className="divide-y px-4">
            {rows.map((request) => (
              <RequestItem
                key={request.id}
                departureId={departureId}
                request={request}
                onAct={(chosen, opener) => {
                  setActing(chosen);
                  show(opener);
                }}
              />
            ))}
          </ul>
        </Card>
      )}
      {acting && (
        <RequestSheet
          key={`${acting.request.id}-${acting.action}`}
          departureId={departureId}
          action={acting.action}
          hasProperties={hasProperties}
          request={rows.find(({ id }) => id === acting.request.id) ?? acting.request}
          waitForAnswer={acting.waitForAnswer}
          sheet={sheet}
          onDone={() => {
            landOn(() => document.getElementById(requestHeadingId(acting.request.id)));
            sheet.onOpenChange(false);
          }}
        />
      )}
    </Section>
  );
}

// `agencyName`: in the page of who did not accept the new terms, with every agency that the person left. No record opens there.
export function RequestItem({
  departureId,
  request,
  agencyName,
  onAct,
}: {
  departureId: string;
  request: CustomerRequest;
  agencyName?: string;
  onAct: (acting: Acting, opener: HTMLElement) => void;
}) {
  const isBeforeTerms = agencyName !== undefined;
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { kind, answer, recorded_on, note } = request;
  // Here and not with the button, which leaves the page with the answer.
  const waitForAnswer = useFocusWhenAnswered(Boolean(answer), headingRef);
  const [failure, setFailure] = useState<Error>();
  const what = kind === "correction" ? "corrigir dados" : `apagar ${whatIsErased(request)}`;
  return (
    <li className="space-y-3 py-4 text-sm wrap-anywhere">
      <div className="space-y-1">
        <h3 ref={headingRef} id={requestHeadingId(request.id)} tabIndex={-1} className="font-semibold">
          Pedido para {what} de {whoAsked(request)}
        </h3>
        <p>
          Feito em {formatDay(recorded_on)}
          {agencyName && `. Você saiu de ${agencyName}`}.
        </p>
      </div>
      {failure && <UnsureFailure error={failure} unsure={unsureAnswer} />}
      {answer && <Answered request={request} />}
      {!answer && kind === "correction" && (
        <>
          <p className="whitespace-pre-line">O que corrigir: {note}</p>
          {isBeforeTerms ? (
            request.has_arrived && <p>Este cliente já está na sua conta. {arrivedBeforeTerms(request)}</p>
          ) : (
            <CustomerRecord request={request} />
          )}
          <Solved departureId={departureId} request={request} headingRef={headingRef} waitForAnswer={waitForAnswer} setFailure={setFailure} />
        </>
      )}
      {!answer && kind === "erasure" && (
        <OpenErasure request={request} isBeforeTerms={isBeforeTerms} onAct={(action, opener) => onAct({ action, request, waitForAnswer }, opener)} />
      )}
    </li>
  );
}

function Answered({ request }: { request: CustomerRequest }) {
  const { kind, answer, answered_on, contest_reason, was_applied, has_arrived } = request;
  const on = answered_on ? ` em ${formatDay(answered_on)}` : "";
  const isErasure = kind === "erasure";
  const kept = stillKept(request);
  return (
    <div className="space-y-1">
      {answer === "done" && !isErasure && <p>Você resolveu{on}.</p>}
      {answer === "done" && isErasure && has_arrived && <p>Você respondeu{on} que já apagou.</p>}
      {answer === "done" && isErasure && !has_arrived && !kept && !isInAgency(request) && <p>Você apagou{on}.</p>}
      {answer === "done" && isErasure && !has_arrived && (kept || isInAgency(request)) && (
        <p>
          Você mandou apagar{on}.
          {!kept && !was_applied && " A imobiliária apaga em seguida, menos os dados que ficam guardados por causa de um negócio fechado."}
        </p>
      )}
      {answer === "contested" && <p>Você contestou{on}.</p>}
      {answer === "contested" && contest_reason && (
        <p className="whitespace-pre-line text-muted-foreground">{contest_reason}</p>
      )}
      {answer === "expired" && <p>Encerrado{on}, sem uma resposta sua.{!kept && " Os dados foram apagados."}</p>}
      {kept && <p>{kept} Eles não vão para a sua conta.</p>}
      {answer === "cancelled" && <p>Encerrado{on}. Nada foi apagado por este pedido.</p>}
      {was_applied && answer !== "expired" && <Applied request={request} />}
    </div>
  );
}

const Applied = ({ request: { was_removed } }: { request: CustomerRequest }) => (
  <p>A imobiliária já apagou estes dados.{!was_removed && " Eles não vão mais para a sua conta."}</p>
);

// The customer is in the individual account of this person, which may not be the one that is open.
function CustomerRecord({ request: { has_arrived, arrived_contact_id } }: { request: CustomerRequest }) {
  const { data: user } = useCurrentUser();
  const isAgency = useIsInAgency();
  if (!has_arrived) return null;
  if (!arrived_contact_id) return <p>O cadastro não está mais em Clientes. Se você o removeu, abra Clientes removidos.</p>;
  if (!user?.workspace || isAgency) return <p>Abra a sua conta individual para ver o cadastro.</p>;
  return (
    <Link
      href={`/clientes/${arrived_contact_id}`}
      className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
    >
      Abrir cadastro
    </Link>
  );
}

function OpenErasure({ request, isBeforeTerms, onAct }: { request: CustomerRequest; isBeforeTerms: boolean; onAct: Act }) {
  const { answer_until, has_arrived, is_held, was_removed, was_applied, is_attached, contested_before } = request;
  const isOver = Boolean(answer_until && answer_until < businessDate());
  const act = (action: RequestAction) => (event: React.MouseEvent<HTMLButtonElement>) =>
    onAct(action, event.currentTarget);
  const label = (text: string) => `${text}: ${whatIsErased(request)} de ${whoAsked(request)}`;
  if (was_applied) return <Applied request={request} />;
  if (isOver) {
    return <p>O prazo terminou. Os dados são apagados quando nada mais obrigar a guardá-los.</p>;
  }
  // Who arrived whole is erased in the record itself.
  const canErase = !has_arrived || isOneItem(request);
  const erase = has_arrived ? "Já apaguei" : "Apagar dados";
  return (
    <>
      <div className="space-y-1">
        {answer_until && (
          <p>
            <strong className="font-semibold">
              Responda até o fim do dia {formatDay(answer_until)}. Sem resposta, os dados são apagados quando nada
              mais obrigar a guardá-los.
            </strong>
          </p>
        )}
        {contested_before && (
          <p>A contestação que você fez antes de sair não vale para a sua cópia. Responda de novo.</p>
        )}
        {has_arrived && isBeforeTerms && <p>Este cliente já está na sua conta. {arrivedBeforeTerms(request)}</p>}
        {has_arrived && !isBeforeTerms && !isOneItem(request) && (
          <p>
            Este cliente já está na sua conta. Responda a ele e, se for o caso, use Anonimizar no cadastro.
          </p>
        )}
        {has_arrived && !isBeforeTerms && isOneItem(request) && (
          <p>Este cliente já está na sua conta. Apague só este dado no cadastro e depois marque aqui.</p>
        )}
        {is_held && <p>Este cliente ainda está num negócio retido. A imobiliária vê a sua resposta.</p>}
        {was_removed && (
          <p>Você tinha removido este cliente. Os dados ficaram na imobiliária, que vê a sua resposta.</p>
        )}
        {is_attached && <p>O pedido escrito da pessoa já foi anexado.</p>}
      </div>
      {!isBeforeTerms && <CustomerRecord request={request} />}
      <div className="flex flex-col gap-2 md:flex-row">
        {canErase && (
          <Button className={buttonClass} aria-label={label(erase)} onClick={act("erase")}>
            {erase}
          </Button>
        )}
        <Button variant="outline" className={buttonClass} aria-label={label("Contestar")} onClick={act("contest")}>
          Contestar
        </Button>
      </div>
    </>
  );
}

function Solved({
  departureId,
  request,
  headingRef,
  waitForAnswer,
  setFailure,
}: {
  departureId: string;
  request: CustomerRequest;
  headingRef: React.RefObject<HTMLElement | null>;
  waitForAnswer: (waits: boolean) => void;
  setFailure: (failure?: Error) => void;
}) {
  const { answerRequest, reload } = useMyDepartureWrites(departureId);
  const [isPending, setPending] = useState(false);

  // Where only what waits is listed, the row goes with the answer, and the focus with it.
  async function leftTheList() {
    // The list is drawn right after it is read.
    await new Promise((drawn) => setTimeout(drawn));
    if (headingRef.current) return false;
    if (document.activeElement === document.body) titleRef.current?.focus();
    return true;
  }

  async function send() {
    if (isPending) return;
    setPending(true);
    setFailure(undefined);
    waitForAnswer(true);
    try {
      await answerRequest(request.id, { answer: "done", saw_arrival: request.has_arrived });
      toast.success("Pedido resolvido.");
      await reload();
      await leftTheList();
    } catch (error) {
      waitForAnswer(false);
      // Read again after any failure: the answer may have been lost, or the request over.
      await reload();
      if (error instanceof Error) setFailure(error);
      if (await leftTheList()) toast.info("Este pedido não está mais aberto.");
    }
    setPending(false);
  }

  return (
    <ConfirmDialog
      trigger={
        <Button
          className={buttonClass}
          aria-disabled={isPending}
          aria-label={`Já resolvi: correção de ${whoAsked(request)}`}
          onClick={(event) => {
            if (isPending) event.preventDefault();
          }}
        >
          {isPending ? "Enviando…" : "Já resolvi"}
        </Button>
      }
      title="Marcar como resolvido?"
      description="O nome do cliente e o que corrigir saem desta página. Não dá para desfazer."
      confirmLabel="Já resolvi"
      destructive={false}
      onConfirm={() => void send()}
      headingRef={headingRef}
    />
  );
}
