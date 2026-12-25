"use client";

import { useEffect, useEffectEvent, useState } from "react";
import { toast } from "sonner";
import { useSwitchAccount } from "@/components/shared/account-list";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { PageHeader } from "@/components/shared/page-header";
import { Pagination } from "@/components/shared/pagination";
import { BackLink } from "@/components/shared/settings-back-link";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { formatDay } from "@/features/customers/shared/components/dates";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { activeAccountId } from "@/lib/api/send";
import { replaceDocument, returnPath, termsPath, useCurrentUser } from "@/lib/session";
import type { CustomerRequest } from "../api/use-record";
import { requestsToAnswerPerPage, useRequestsToAnswer, type RequestToAnswer } from "../api/use-requests-to-answer";
import { RequestItem, type Acting } from "./customer-requests";
import { Section } from "./held-deals";
import { RequestSheet } from "./request-sheet";
import { requestHeadingId, requestsToAnswerPath, whatIsErased, whoAsked } from "./request-texts";
import { titleRef } from "./title-ref";

type Chosen = { request: RequestToAnswer } & Pick<Acting, "action" | "waitForAnswer">;
const openedHere = "contestar";
const goBack = () => returnPath(window.location.search);

// As the page of the departure reads it. This reading brings only what waits for an answer, and never the record.
// In the agency, the owner and the administrators read the contest, as they do of a customer who is still held.
function asCustomerRequest({ contest, departure, ...request }: RequestToAnswer): CustomerRequest {
  return {
    contested_before: false,
    has_arrived: false,
    has_own_erasure_request: false,
    is_held: Boolean(contest),
    was_removed: false,
    ...departure,
    ...request,
    waits_for_rental: false,
    was_applied: false,
  };
}

// What silence would erase, for who did not accept the new terms: no menu, and no way to a record.
export function RequestsToAnswerPage() {
  const { data: user } = useCurrentUser();
  // Only on opening: who accepts in another tab, with something typed here, goes on.
  const [isBeforeTerms] = useState(Boolean(user?.pending_terms?.outdated));
  useEffect(() => {
    if (!isBeforeTerms) replaceDocument(goBack());
  }, [isBeforeTerms]);
  if (!user || !isBeforeTerms) return null;
  return (
    <div className="space-y-6">
      <PageHeader
        title="Pedidos de clientes"
        description="Você pode responder antes de aceitar os novos Termos."
        before={<BackLink href={termsPath(goBack())}>Voltar</BackLink>}
      />
      <Requests activeId={activeAccountId(user)} />
    </div>
  );
}

function Requests({ activeId }: { activeId?: string }) {
  const [page, setPage] = useState(1);
  const { data, isError, isPending, isFetching, refetch } = useRequestsToAnswer(page);
  const { sheet, show, landOn } = useSheet(titleRef);
  const [chosen, setChosen] = useState<Chosen>();
  const switching = useSwitchAccount();
  const rows = data?.data ?? [];
  // The last one of the last page was answered.
  if (data && rows.length === 0 && page > 1) setPage(1);

  function open(next: Chosen, opener: HTMLElement) {
    setChosen(next);
    show(opener);
  }
  // Back from the change of account, which opens another document: only now is anything typed.
  const openFromAddress = useEffectEvent(() => {
    const url = new URL(window.location.href);
    const id = url.searchParams.get(openedHere);
    if (!id) return;
    url.searchParams.delete(openedHere);
    window.history.replaceState(window.history.state, "", url);
    const request = rows.find((row) => row.id === id);
    // With more pages, it may only be in another one.
    if (!request && data && data.meta.total <= requestsToAnswerPerPage) toast.info("Este pedido não está mais aberto.");
    const heading = document.getElementById(requestHeadingId(id));
    if (request?.contest && request.contest.workspace_id === activeId && heading) {
      open({ request, action: "contest", waitForAnswer: () => {} }, heading);
    }
  });
  const isRead = data !== undefined;
  useEffect(() => {
    if (!isRead) return;
    const frame = requestAnimationFrame(() => openFromAddress());
    return () => cancelAnimationFrame(frame);
  }, [isRead]);

  if (isPending) return <LoadingRows rows={2} />;
  const isOpen = rows.some(({ id }) => id === chosen?.request.id);
  const current = rows.find(({ id }) => id === chosen?.request.id) ?? chosen?.request;
  return (
    <>
      {isError && (
        <LoadFailure
          retrying={isFetching}
          onRetry={() => {
            titleRef.current?.focus();
            void refetch();
          }}
        >
          Não foi possível {data ? "atualizar" : "carregar"} os pedidos de clientes. Pode haver um com prazo.
        </LoadFailure>
      )}
      {switching.failure && (
        <div key={switching.failure.text} ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{switching.failure.text}</FormAlert>
        </div>
      )}
      {data && rows.length === 0 && page === 1 && <p>Nenhum pedido espera a sua resposta.</p>}
      {rows.length > 0 && (
        <Section title="Esperam a sua resposta">
          <Card className="py-0">
            <ul className="divide-y px-4">
              {rows.map((request) => {
                const { contest, departure, id } = request;
                if (departure) {
                  return (
                    <RequestItem
                      key={id}
                      departureId={departure.departure_id}
                      request={asCustomerRequest(request)}
                      agencyName={departure.agency_name ?? "uma imobiliária"}
                      onAct={({ action, waitForAnswer }, opener) => open({ request, action, waitForAnswer }, opener)}
                    />
                  );
                }
                if (!contest) return null;
                return (
                  <ContestItem
                    key={id}
                    request={request}
                    contest={contest}
                    isActive={contest.workspace_id === activeId}
                    isSwitching={switching.pendingId !== undefined}
                    onContest={(opener) => {
                      if (contest.workspace_id === activeId) {
                        return open({ request, action: "contest", waitForAnswer: () => {} }, opener);
                      }
                      void switching.open(
                        { id: contest.workspace_id },
                        // The page that the person wanted is of the account they leave.
                        requestsToAnswerPath("/", { [openedHere]: id }),
                      );
                    }}
                  />
                );
              })}
            </ul>
          </Card>
        </Section>
      )}
      {data && data.meta.total > requestsToAnswerPerPage && (
        <Pagination
          page={page}
          totalPages={Math.ceil(data.meta.total / requestsToAnswerPerPage)}
          total={data.meta.total}
          onPageChange={(next) => {
            setPage(next);
            titleRef.current?.focus();
          }}
        />
      )}
      {chosen && current && (
        <RequestSheet
          key={`${current.id}-${chosen.action}`}
          departureId={current.departure?.departure_id}
          action={chosen.action}
          hasProperties={Boolean(current.departure?.has_properties)}
          // Out of the list, it no longer waits for this person.
          request={{ ...asCustomerRequest(current), answer: isOpen ? null : "cancelled" }}
          isBeforeTerms
          waitForAnswer={chosen.waitForAnswer}
          sheet={sheet}
          onDone={() => {
            landOn(() => null);
            sheet.onOpenChange(false);
          }}
        />
      )}
    </>
  );
}

function ContestItem({
  request,
  contest: { account_name, reason },
  isActive,
  isSwitching,
  onContest,
}: {
  request: RequestToAnswer;
  contest: NonNullable<RequestToAnswer["contest"]>;
  isActive: boolean;
  isSwitching: boolean;
  onContest: (opener: HTMLElement) => void;
}) {
  const { id, answer_until, is_attached, recorded_on } = request;
  const shown = asCustomerRequest(request);
  const what = `${whatIsErased(shown)} de ${whoAsked(shown)}`;
  const account = account_name ?? "a imobiliária";
  return (
    <li className="space-y-3 py-4 text-sm wrap-anywhere">
      <div className="space-y-1">
        <h3 id={requestHeadingId(id)} tabIndex={-1} className="font-semibold">
          Pedido para apagar {what}
        </h3>
        <p>
          Feito em {formatDay(recorded_on)}, na conta {account}.
        </p>
        {reason && <p className="whitespace-pre-line">Motivo do pedido: {reason}</p>}
        {answer_until && (
          <p>
            <strong className="font-semibold">
              Você pode contestar até o fim do dia {formatDay(answer_until)}. Sem resposta, os dados são apagados quando
              nada mais obrigar a guardá-los.
            </strong>
          </p>
        )}
        {is_attached && <p>O pedido escrito da pessoa já foi anexado.</p>}
        {!isActive && <p>Para contestar, você passa para a conta {account}.</p>}
      </div>
      <Button
        variant="outline"
        className="h-11 w-full aria-disabled:opacity-50 md:h-9 md:w-auto"
        aria-disabled={isSwitching}
        aria-label={`Contestar: ${what}`}
        onClick={(event) => {
          if (!isSwitching) onContest(event.currentTarget);
        }}
      >
        Contestar
      </Button>
    </li>
  );
}
