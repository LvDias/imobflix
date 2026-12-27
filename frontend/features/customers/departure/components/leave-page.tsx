"use client";

import Link from "next/link";
import { newAccounts } from "@/components/shared/account-kind";
import { notFound } from "next/navigation";
import { ErrorState } from "@/components/shared/error-state";
import { pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { BackLink } from "@/components/shared/settings-back-link";
import { Card } from "@/components/ui/card";
import { useIsInAgency } from "@/features/customers/shared/api/use-ownership";
import { formatDay } from "@/features/customers/shared/components/dates";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { ApiError } from "@/lib/api/client";
import { termsPath, useCurrentUser } from "@/lib/session";
import { useDeparturePreview, useRereadDeparture, type ContestableDeal, type DeparturePreview } from "../api/use-departure";
import { ConfirmDeparture, GoToEnd } from "./confirm-departure";
import { DepartingCustomers } from "./departing-customers";
import { DepartingProperties, PropertiesLeftBehind, PropertiesTotal } from "./departing-properties";
import { DepartureSummary } from "./departure-summary";
import {
  customersText,
  dealName,
  dealsText,
  firstOnesText,
  heldSummary,
  leaveEffect,
  lowerFirst,
  pausedHoldText,
  seenDealsText,
  unseenCustomer,
  unseenDeal,
} from "./departure-texts";
import { ClosedSection } from "./folded-section";
import { HeldDeals, OtherDeals, Section } from "./held-deals";
import { useOwnAccount } from "./my-arrivals";

const departuresPath = "/configuracoes/seguranca/saidas";

// With new terms to accept, the API tells only which agencies the person may leave, and nothing else of the accounts.
function useWaitingTerms() {
  const { data: user } = useCurrentUser();
  return user?.pending_terms?.outdated && !user.workspace ? user.pending_terms : undefined;
}

function useOwnAccountName() {
  const { own } = useOwnAccount();
  const terms = useWaitingTerms();
  return own?.name ?? terms?.own_account_name;
}

export function LeavePage() {
  const { data: user } = useCurrentUser();
  const inAgency = useIsInAgency();
  const terms = useWaitingTerms();
  const ownName = useOwnAccountName();
  const account = terms
    ? terms.agencies_to_leave?.find(({ id }) => id === terms.active_workspace_id)
    : user?.workspaces?.find(({ id }) => id === user.workspace?.id);
  const accountName = account?.name ?? "imobiliária";
  // The owner has no departure.
  const isOn = Boolean(user?.departures_enabled);
  const allowed = isOn && (terms ? Boolean(account) : inAgency && user?.workspace?.role !== "owner");
  const query = useDeparturePreview(undefined, allowed);
  const reread = useRereadDeparture(query);
  if (user && !isOn) notFound();
  const forbidden = !allowed || (query.error instanceof ApiError && query.error.status === 403);

  return (
    <div className="space-y-6">
      <PageHeader
        title={account && !forbidden ? `Sair de ${account.name}` : "Sair da imobiliária"}
        description={
          forbidden
            ? undefined
            : `${terms ? "Você pode sair antes de aceitar os novos Termos. " : ""}Confira o que vai com você e o que fica. Nada muda até você confirmar no fim.`
        }
        before={
          terms ? (
            <BackLink href={termsPath()}>Voltar</BackLink>
          ) : (
            <BackLink href="/configuracoes/membros">Membros</BackLink>
          )
        }
      />
      {forbidden && <ErrorState {...pageForbidden} />}
      {!forbidden && query.isPending && <LoadingRows rows={6} />}
      {!forbidden && query.isError && !query.data && (
        <ErrorState
          description="Não foi possível carregar o que vai com você."
          retrying={query.isFetching}
          onRetry={() => void query.refetch()}
        />
      )}
      {!forbidden && query.data && (
        <ConfirmDeparture
          preview={query.data}
          onReread={reread}
          changed={[
            "Algo mudou desde que você abriu esta página. Nada foi feito. Confira de novo antes de sair.",
            "Algo mudou desde que você abriu esta página. Nada foi feito. Não foi possível carregar os dados novos: recarregue a página antes de sair.",
          ]}
          texts={{
            button: "Sair da imobiliária",
            title: `Sair de ${accountName}?`,
            effect: leaveEffect(query.data, ownName ? undefined : (query.data.documents_kept_until ?? null)),
            submit: "Sair da imobiliária",
            pending: "Saindo…",
            notDone: `Você não saiu de ${accountName}.`,
            ...(terms
              ? {
                  unsure:
                    "Não deu para confirmar se você saiu. Se a imobiliária ainda aparecer nos novos Termos, você não saiu.",
                  proof: { label: "Ver os novos Termos", href: termsPath() },
                  // The id of the departure goes at the end: accepting the terms opens it.
                  done: {
                    path: termsPath(departuresPath),
                    notice: `Você saiu de ${accountName}. Para ver a sua saída, aceite os novos Termos.`,
                  },
                }
              : {
                  unsure: "Não deu para confirmar se você saiu. Confira em Suas saídas antes de tentar de novo.",
                  proof: { label: "Ver suas saídas", href: departuresPath },
                  done: { path: departuresPath, notice: `Você saiu de ${accountName}.` },
                }),
            gone: {
              path: terms ? termsPath(departuresPath) : departuresPath,
              notice: `Você já não faz parte de ${accountName}.`,
            },
          }}
        >
          <Preview preview={query.data} />
        </ConfirmDeparture>
      )}
    </div>
  );
}

function Preview({ preview }: { preview: DeparturePreview }) {
  const { goes, held, stays, held_until, held_deals, contestable_deals, removed_customers, properties } = preview;
  const { held_customers, held_customers_total, contestable_total, is_delivery_paused, has_referrals } = preview;
  const moreHeld = firstOnesText(held_deals.length, held.deals);
  const leavesClosedDeals = goes.customers > 0 || held.customers > 0 || stays.deals > 0;
  const leavesReferrals = has_referrals && (goes.customers > 0 || held.customers > 0);
  return (
    <>
      <DepartureSummary
        rows={[
          {
            label: "Vão com você",
            value: (
              <>
                <p>{`${customersText(goes.customers)} e ${lowerFirst(seenDealsText(goes.deals))}`}</p>
                <PropertiesTotal total={properties.goes.total} />
              </>
            ),
          },
          {
            label: "Ficam retidos",
            value:
              held.deals === 0 ? (
                "Nenhum negócio"
              ) : (
                <>
                  <p>
                    {dealsText(held.deals)}
                    {held.customers > 0 && `, com ${customersText(held.customers)} ${held.customers === 1 ? "seu" : "seus"}`}
                  </p>
                  <PropertiesTotal total={properties.held.total} />
                  {held_until && (
                    <p className="font-normal">Prazo da retenção: até o fim do dia {formatDay(held_until)}</p>
                  )}
                  {held_until && is_delivery_paused && <p className="font-normal">{pausedHoldText}</p>}
                </>
              ),
          },
          {
            label: "Ficam na imobiliária",
            value: (
              <>
                <p>{`${customersText(stays.customers)} que você atende e ${lowerFirst(seenDealsText(stays.deals))}`}</p>
                <PropertiesTotal total={properties.stays.total} suffix=" em que você é captador" />
              </>
            ),
          },
        ]}
      />
      <GoToEnd />
      <Section title="O que acontece quando você sair">
        <WhatHappens preview={preview} />
      </Section>
      {(leavesClosedDeals || removed_customers > 0 || properties.removed > 0 || properties.leaves_private_notes) && (
        <Section title="O que não vai com você">
          <ul className="list-disc space-y-2 pl-5 text-sm wrap-anywhere">
            <PropertiesLeftBehind properties={properties} />
            {removed_customers > 0 && (
              <li>
                {removed_customers === 1
                  ? "1 cliente que você tinha removido fica na imobiliária. Se ele pedir"
                  : `${removed_customers} clientes que você tinha removido ficam na imobiliária. Se um deles pedir`}{" "}
                para corrigir ou apagar os dados, você pode registrar o pedido na página da sua saída.
              </li>
            )}
            {leavesClosedDeals && (
              <li>Negócios fechados ficam na imobiliária. Dos clientes que vão para você, você guarda só o imóvel e a data.</li>
            )}
            {leavesReferrals && (
              <li>Quem indicou um cliente só vai com você, com a observação e o motivo de não valer, se só você registrou e se quem indicou também for.</li>
            )}
          </ul>
        </Section>
      )}
      <div className="space-y-2">
        {held_deals.length > 0 && (
          <ClosedSection title="Negócios retidos" summary={heldSummary(held.deals)}>
            <p className="text-sm">
              Ficam na imobiliária até fechar, ser perdidos, liberados ou o prazo acabar. Se um deles fechar, o negócio
              fica na imobiliária, e o seu cliente vai para você.
            </p>
            <HeldDeals deals={held_deals} />
            {moreHeld && <p className="text-sm text-muted-foreground">{moreHeld}</p>}
            {held_customers.length > 0 && <OtherDeals customers={held_customers} total={held_customers_total} />}
          </ClosedSection>
        )}
        {goes.customers > 0 && (
          <DepartingCustomers
            group="goes"
            title="Clientes que vão com você"
            summary={`${customersText(goes.customers)}. Veja o que vai e o que fica de cada um.`}
          />
        )}
        {/* stays.deals also counts closed deals of customers that go, and this list has none of those. */}
        {stays.customers > 0 && (
          <DepartingCustomers
            group="stays"
            title="Clientes que ficam"
            summary={`${customersText(stays.customers)} que você atende.`}
          />
        )}
        <DepartingProperties properties={properties} />
        {contestable_deals.length > 0 && (
          <ClosedSection
            title="Negócios que você pode contestar"
            summary={`${dealsText(contestable_total)}. Você contesta depois de sair, na página da sua saída.`}
          >
            <p className="text-sm">Depois de sair, você pode contestar cada um na página da sua saída.</p>
            <Contestable deals={contestable_deals} total={contestable_total} />
          </ClosedSection>
        )}
      </div>
    </>
  );
}

function WhatHappens({ preview: { attended_by_colleagues, documents_kept_until, is_delivery_paused } }: { preview: DeparturePreview }) {
  const ownName = useOwnAccountName();
  const terms = useWaitingTerms();
  return (
    <ul className="list-disc space-y-2 pl-5 text-sm wrap-anywhere">
      <li>
        Você perde o acesso a esta conta na hora. Links de arquivos já abertos funcionam por mais alguns minutos.
      </li>
      {ownName ? (
        <li>
          Os seus clientes vão para {ownName}. Quem tem acesso a clientes nessa conta verá os que chegarem.
        </li>
      ) : (
        <li>
          Você ainda não tem conta individual. Os seus clientes esperam por você até você criar uma, que é grátis.
          {documents_kept_until &&
            ` Crie até o fim do dia ${formatDay(documents_kept_until)}: depois, os documentos e arquivos podem ser apagados.`}{" "}
          {terms ? (
            "Para criar, é preciso aceitar os novos Termos."
          ) : (
            <Link href={newAccounts.individual.path} className="text-primary underline">
              Criar conta individual
            </Link>
          )}
        </li>
      )}
      {is_delivery_paused && (
        <li>
          A entrega está parada no momento: os seus clientes e imóveis saem da imobiliária, mas ainda não chegam à sua
          conta.
        </li>
      )}
      {attended_by_colleagues > 0 && (
        <li>
          {attended_by_colleagues === 1
            ? "1 dos seus clientes é atendido por colegas, que perdem o acesso."
            : `${attended_by_colleagues} dos seus clientes são atendidos por colegas, que perdem o acesso.`}
        </li>
      )}
      <li>
        Pedidos em aberto para mudar quem trouxe um cliente são cancelados. Vale o que está marcado hoje.
      </li>
      <li>Se a imobiliária convidar você de novo, você começa do zero.</li>
    </ul>
  );
}

function Contestable({ deals, total }: { deals: ContestableDeal[]; total: number }) {
  const more = firstOnesText(deals.length, total);
  return (
    <>
      <Card className="py-0">
        <ul className="divide-y px-4">
          {deals.map(({ id, property_title, is_seen, contact, reason, happened_on }) => (
            <li key={id} className="space-y-1 py-4 text-sm wrap-anywhere">
              <h3 className="font-semibold">{is_seen ? dealName(property_title) : unseenDeal}</h3>
              <p>{contact?.name ?? unseenCustomer}</p>
              <p>
                {reason === "lost"
                  ? "A imobiliária marcou como perdido"
                  : "A imobiliária tirou o negócio de Documentação"}{" "}
                em {formatDay(happened_on)}.
              </p>
            </li>
          ))}
        </ul>
      </Card>
      {more && <p className="text-sm text-muted-foreground">{more}</p>}
    </>
  );
}
