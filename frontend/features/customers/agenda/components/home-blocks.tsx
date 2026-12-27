"use client";

import { Hourglass, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useId, useRef } from "react";
import { businessDate } from "@/components/shared/business-date";
import { FirstStep } from "@/components/shared/first-step";
import { hasFailed, HomeBlock, NoticeWait, withMore } from "@/components/shared/home-block";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { useFollowUpSource } from "@/features/customers/shared/api/use-follow-up-source";
import { usePendingArrivals } from "@/features/customers/shared/api/use-arrival";
import { useErasuresToAnswer } from "@/features/customers/shared/api/use-erasures";
import { useHasNoContacts, useHasNoDeals } from "@/features/customers/shared/api/use-no-contacts";
import { useStageNames } from "@/features/customers/shared/api/use-stage-names";
import { useUnseenNotices } from "@/features/customers/shared/api/use-owner-notices";
import { useRequestsToAnswer } from "@/features/customers/shared/api/use-ownership-requests";
import { useSideRequestsToAnswer } from "@/features/customers/properties/api/use-side-requests";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import { DealLink } from "@/features/customers/shared/components/deal-link";
import { erasedItem } from "@/features/customers/shared/components/erasure-status";
import { FollowUpItem } from "@/features/customers/shared/components/follow-up-item";
import { FollowUpProvider, NewFollowUpButton } from "@/features/customers/shared/components/follow-ups";
import { proposalState, proposalTitle } from "@/features/customers/shared/components/proposal-text";
import type { PropertySlots } from "@/features/customers/shared/components/property-slots";
import { RequestChange } from "@/features/customers/shared/components/request-change";
import { useCurrentUser } from "@/lib/session";
import {
  homeItems,
  useBirthdays,
  useFollowUpsForHome,
  useFirstFollowUp,
  useNewLeads,
  useOpenProposals,
  useStoppedDeals,
} from "../api/use-agenda";
import { BirthdayItem } from "./birthday-item";
import { LoadMore } from "@/features/customers/shared/components/load-more";

function BlockLink({ href, children }: { href: string; children: string }) {
  return (
    <Button asChild variant="outline" className="h-11 md:h-9">
      <Link href={href}>{children}</Link>
    </Button>
  );
}

// Only when there is something to answer: loading or failing must not push the day's work around.
export function RequestsBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useRequestsToAnswer();
  const sides = useSideRequestsToAnswer().data;
  const ofCustomers = query.data?.meta.total ?? 0;
  const total = ofCustomers + (sides?.meta.total ?? 0);
  if (!total) return null;
  const moreSides = sides ? sides.meta.total - sides.data.length : 0;
  return (
    <HomeBlock
      title="Pedidos para responder"
      count={total}
      empty=""
      query={query}
      headingRef={headingRef}
      action={ofCustomers > 0 && <BlockLink href="/clientes/pedidos">Ver pedidos</BlockLink>}
    >
      <ul className="divide-y">
        {query.data?.data.map((request) => (
          <li key={request.id} className="space-y-1 py-3 text-sm wrap-anywhere">
            <Link
              href={`/clientes/${request.contact_id}#atendimento`}
              className="inline-flex min-h-11 items-center font-semibold text-primary underline md:min-h-0"
            >
              {request.contact_name}
            </Link>
            <p><RequestChange request={request} /></p>
            <p className="text-muted-foreground">Pedido em {formatDay(localDateTime(request.created_at).date)}</p>
          </li>
        ))}
        {sides?.data.map(({ id, property, belongs_to, captor, created_at }) => (
          <li key={id} className="space-y-1 py-3 text-sm wrap-anywhere">
            <Link
              href={`/imoveis/${property.id}#captacao`}
              className="inline-flex min-h-11 items-center font-semibold text-primary underline md:min-h-0"
            >
              {property.code}: passar o imóvel para {belongs_to === "agency" ? "a imobiliária" : (captor?.name ?? "o captador")}
            </Link>
            <p>{property.title}</p>
            <p className="text-muted-foreground">Pedido em {formatDay(localDateTime(created_at).date)}</p>
          </li>
        ))}
      </ul>
      {moreSides > 0 && (
        <p className="text-sm text-muted-foreground">
          {moreSides === 1 ? "Há mais 1 pedido sobre um imóvel." : `Há mais ${moreSides} pedidos sobre imóveis.`}
        </p>
      )}
    </HomeBlock>
  );
}

// First of the page: a term is running.
export function ErasuresBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useErasuresToAnswer();
  const total = query.data?.meta.total;
  if (!query.data || !total) return null;
  const rows = query.data.data
    .map((request) => ({
      request,
      // The record of who was removed, or left with a broker, does not open.
      hasRecord: !request.is_contact_removed && !request.is_only_agency_copy,
      isQuestion: (request.waits_for_answer || Boolean(request.items_waiting_since)) && !request.can_contest,
      since: request.waiting_since ?? request.items_waiting_since ?? "",
      until: (request.can_contest ? request.contest_until : request.attach_until) ?? "",
    }))
    // A question waits forever, so it is the one that only ends with an answer: the oldest first.
    .sort(
      (a, b) =>
        Number(b.isQuestion) - Number(a.isQuestion) ||
        (a.isQuestion
          ? a.since.localeCompare(b.since)
          : a.until.localeCompare(b.until)),
    )
    .slice(0, 5);
  return (
    <HomeBlock
      title="Pedidos para apagar dados"
      count={total}
      empty=""
      query={query}
      headingRef={headingRef}
      action={<BlockLink href="/clientes/apagamentos">Ver pedidos</BlockLink>}
    >
      <ul className="divide-y">
        {rows.map(({ request, hasRecord, isQuestion, until }) => (
          <li key={request.id} className="space-y-1 py-3 text-sm wrap-anywhere">
            <p className="font-semibold">Apagar {erasedItem(request)}</p>
            <p>
              {request.contact_name && !hasRecord ? (
                request.contact_name
              ) : request.contact_name ? (
                <Link
                  href={`/clientes/${request.contact_id}`}
                  className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
                >
                  {request.contact_name}
                </Link>
              ) : (
                <span className="text-muted-foreground">
                  {request.is_only_agency_copy ? "Cliente que saiu da imobiliária" : "Cliente que você não atende mais"}
                </span>
              )}
            </p>
            <p>
              {isQuestion ? (
                <span className="flex flex-wrap items-center gap-x-2">
                  <Link
                    href={hasRecord ? `/clientes/${request.contact_id}` : "/clientes/apagamentos"}
                    className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
                  >
                    {request.waits_for_answer ? "Responder" : "Conferir"}{" "}
                    <span className="sr-only">
                      {request.waits_for_answer ? "ao" : "o"} pedido para apagar {erasedItem(request)}
                    </span>
                  </Link>
                  {request.is_late && (
                    <StatusBadge status={{ label: "Atrasado", icon: TriangleAlert, tone: "warning" }} />
                  )}
                </span>
              ) : (
                `${request.can_contest ? "Contestar" : "Anexar"} até ${formatDay(until)}`
              )}
            </p>
          </li>
        ))}
      </ul>
    </HomeBlock>
  );
}

export function ArrivalsBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = usePendingArrivals();
  if (!query.data) return null;
  return (
    <HomeBlock
      title="Clientes que chegaram"
      count={query.data}
      empty=""
      query={query}
      headingRef={headingRef}
      action={<BlockLink href="/clientes?chegada=pendentes">Ver clientes</BlockLink>}
    >
      <p className="text-sm">Avise cada um e confira o cadastro.</p>
    </HomeBlock>
  );
}

// Its number is not the one of the notices: opening Avisos marks them as seen, and these go on waiting.
export function DeparturesBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useUnseenNotices();
  const waiting = query.data?.waiting_in_departures;
  const total = waiting ? waiting.customer_requests + waiting.erasures_to_confirm + waiting.deals_to_answer : 0;
  if (!total) return null;
  return (
    <HomeBlock
      title="Esperam por você em Quem saiu"
      count={total}
      empty=""
      query={query}
      headingRef={headingRef}
      action={<BlockLink href="/configuracoes/membros/saidas">Ver em Quem saiu</BlockLink>}
    >
      {null}
    </HomeBlock>
  );
}

// Only how many: they tell what already happened, and are above the work of the day.
export function NoticesBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useUnseenNotices();
  const total = query.data?.meta.total;
  if (!total) return null;
  return (
    <HomeBlock
      title="Avisos novos"
      count={total}
      empty=""
      query={query}
      headingRef={headingRef}
      action={<BlockLink href="/clientes/avisos">Ver avisos</BlockLink>}
    >
      {null}
    </HomeBlock>
  );
}

// Without a customer there is no routine to talk about: an empty block gives its place to FirstCustomer, and says nothing
// until that is known.
function useRoutine(total: number | undefined) {
  const { data: noContacts, isPending } = useHasNoContacts(true);
  return { count: total === 0 && isPending ? undefined : total, hidden: Boolean(noContacts) && !total };
}

const lateItems = 3;

export function TodayBlock({ PropertySearch }: { PropertySearch?: PropertySlots["Search"] }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useFollowUpsForHome();
  const source = useFollowUpSource();
  // By the day and not by being late: what had an hour that has just passed is still of today.
  const ofToday = query.data?.filter(({ due_on }) => due_on >= businessDate()) ?? [];
  // Somebody waits for the broker in each visit: none is cut.
  const visits = ofToday.filter(({ visit }) => visit);
  const others = ofToday.filter(({ visit }) => !visit).slice(0, Math.max(homeItems - visits.length, 0));
  const today = [...visits, ...others];
  const late = query.data?.filter(({ due_on }) => due_on < businessDate()).slice(0, lateItems) ?? [];
  const more = (query.data?.length ?? 0) - today.length - late.length;
  const { count, hidden } = useRoutine(query.data?.length);
  const next = useFirstFollowUp(count === 0 && !hidden);
  if (hidden) return null;
  return (
    <FollowUpProvider source={source} PropertySearch={PropertySearch}>
      <HomeBlock
        title="Para hoje"
        count={count === 0 && next.isPending ? undefined : count}
        empty={
          next.data === null ? (
            <div className="space-y-3">
              <p className="text-sm text-muted-foreground">
                Nenhum follow-up marcado. Anote a próxima conversa e ela aparece aqui no dia.
              </p>
              <NewFollowUpButton headingRef={headingRef} />
            </div>
          ) : (
            <div>
              <p className="text-sm text-muted-foreground">Tudo em dia. Nada para hoje.</p>
              {next.data && (
                <>
                  <p className="pt-3 text-sm text-muted-foreground">O próximo:</p>
                  <ul>
                    <FollowUpItem followUp={next.data} headingRef={headingRef} removable={false} />
                  </ul>
                </>
              )}
            </div>
          )
        }
        query={query}
        headingRef={headingRef}
        action={<BlockLink href="/agenda?ver=follow-ups">{withMore("Ver agenda", more)}</BlockLink>}
      >
        <ul className="divide-y">
          {[...today, ...late].map((followUp) => (
            <FollowUpItem key={followUp.id} followUp={followUp} headingRef={headingRef} reach removable={false} />
          ))}
        </ul>
      </HomeBlock>
    </FollowUpProvider>
  );
}

function waitingText(since: string, now: number) {
  const minutes = Math.floor((now - Date.parse(since)) / 60_000);
  if (minutes < 1) return "Espera há menos de 1 minuto";
  const hours = Math.floor(minutes / 60);
  const days = Math.floor(hours / 24);
  const [count, unit] = days ? [days, "dia"] : hours ? [hours, "hora"] : [minutes, "minuto"];
  return `Espera há ${count} ${unit}${count === 1 ? "" : "s"}`;
}

// Above the work of the day, and only with somebody in it. Its failure shows, unlike the notices beside it: nobody would
// know that a person waits.
export function NewLeadsBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const { data: user } = useCurrentUser();
  const leads = useNewLeads(user?.workspace?.permissions.includes("customer:read") ?? false);
  if (!leads.data?.total && !hasFailed(leads)) return <NoticeWait query={leads} />;
  return (
    <HomeBlock title="Contatos novos pelo site" count={leads.data?.total} empty="" query={leads} headingRef={headingRef}>
      <p className="text-sm text-muted-foreground">Anote a conversa ou marque um follow-up, e a pessoa sai daqui.</p>
      <ul ref={listRef} className="divide-y">
        {leads.data?.rows.map((deal) => (
          <li key={deal.id} tabIndex={-1} className="space-y-1 py-3 text-sm">
            <p className="text-base font-semibold wrap-anywhere md:text-sm">{deal.waiting_name ?? deal.customer.name}</p>
            <p>
              <DealLink
                deal={{ id: deal.id, property_title: deal.property_title || `Negócio de ${deal.customer.name}` }}
              />
            </p>
            {deal.waiting_since && (
              <p className="inline-flex items-center gap-1 text-warning">
                <Hourglass className="size-4 shrink-0" aria-hidden />
                {/* The same list read again draws the block again only because of this time. */}
                {waitingText(deal.waiting_since, leads.dataUpdatedAt)}
              </p>
            )}
          </li>
        ))}
      </ul>
      <LoadMore query={leads} listRef={listRef}>
        Mostrar mais
      </LoadMore>
    </HomeBlock>
  );
}

export function StoppedDealsBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const deals = useStoppedDeals();
  const stages = useStageNames();
  if (!deals.data?.total && !hasFailed(deals)) return <NoticeWait query={deals} />;
  return (
    <HomeBlock
      title="Negócios parados"
      count={stages.data && deals.data?.total}
      empty=""
      query={{
        isLoadingError: deals.isLoadingError || stages.isLoadingError,
        refetch: () => Promise.all([deals, stages].filter(({ isError }) => isError).map(({ refetch }) => refetch())),
      }}
      headingRef={headingRef}
    >
      <ul ref={listRef} className="divide-y">
        {deals.data?.rows.map((deal) => (
          <li key={deal.id} tabIndex={-1} className="space-y-1 py-3 text-sm">
            <p className="text-base font-semibold wrap-anywhere md:text-sm">{deal.customer.name}</p>
            <p>
              <DealLink
                deal={{ id: deal.id, property_title: deal.property_title || `Negócio de ${deal.customer.name}` }}
              />
            </p>
            <p className="flex flex-wrap gap-x-3">
              <span className="text-muted-foreground wrap-anywhere">{stages.data?.get(deal.stage_id)}</span>
              {typeof deal.stopped_days === "number" && (
                <span className="inline-flex items-center gap-1 text-warning">
                  <Hourglass className="size-4" aria-hidden />
                  Parado há {deal.stopped_days} {deal.stopped_days === 1 ? "dia" : "dias"}
                </span>
              )}
            </p>
          </li>
        ))}
      </ul>
      <LoadMore query={deals} listRef={listRef}>
        Mostrar mais
      </LoadMore>
    </HomeBlock>
  );
}

export function OpenProposalsBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const isOn = Boolean(useCurrentUser().data?.proposals_on_home_enabled);
  const proposals = useOpenProposals(isOn);
  if (!isOn) return null;
  if (!proposals.data?.total && !hasFailed(proposals)) return <NoticeWait query={proposals} />;
  return (
    <HomeBlock
      title="Propostas abertas"
      count={proposals.data?.total}
      empty=""
      query={proposals}
      headingRef={headingRef}
    >
      <ul ref={listRef} className="divide-y">
        {proposals.data?.rows.map(({ id, amount_cents, customer_name, deal, proposal }) => (
          <li key={id} tabIndex={-1} className="space-y-1 py-3 text-sm">
            <p className="text-base font-semibold wrap-anywhere md:text-sm">{customer_name}</p>
            <p>
              <DealLink
                deal={{ ...deal, property_title: deal.property_title || (customer_name && `Negócio de ${customer_name}`) }}
              />
            </p>
            <p>{proposalTitle(proposal, amount_cents)}</p>
            {proposal.status === "expired" ? (
              <StatusBadge status={{ label: proposalState(proposal), icon: TriangleAlert, tone: "warning" }} />
            ) : (
              <p className="text-muted-foreground">{proposalState(proposal)}</p>
            )}
          </li>
        ))}
      </ul>
      <LoadMore query={proposals} listRef={listRef}>
        Mostrar mais
      </LoadMore>
    </HomeBlock>
  );
}

export function BirthdaysBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useBirthdays();
  const today = query.data?.filter(({ birthday_on }) => birthday_on === businessDate());
  if (!today?.length && !hasFailed(query)) return <NoticeWait query={query} />;
  return (
    <HomeBlock
      title="Aniversários de hoje"
      count={today?.length}
      empty=""
      query={query}
      headingRef={headingRef}
      action={<BlockLink href="/agenda?ver=aniversarios">Ver próximos</BlockLink>}
    >
      <ul className="divide-y">
        {today?.slice(0, homeItems).map((birthday) => (
          <BirthdayItem key={birthday.id} birthday={birthday} />
        ))}
      </ul>
    </HomeBlock>
  );
}

export function FirstCustomer({ children }: { children?: React.ReactNode }) {
  const id = useId();
  const { data: user } = useCurrentUser();
  const can = (permission: string) => Boolean(user?.workspace?.permissions.includes(permission));
  const { data: noContacts } = useHasNoContacts(can("customer:read"));
  if (!noContacts) return null;
  const canRegister = can("customer:write");
  return (
    <section aria-labelledby={id}>
      <Card className="gap-4 p-4">
        <div className="space-y-1">
          <h2 id={id} className="text-base font-semibold">
            {canRegister ? "Comece pelo primeiro cliente" : "Nenhum cliente ainda"}
          </h2>
          <p className="text-sm text-muted-foreground">
            {canRegister
              ? "Com nome e WhatsApp, você cadastra o cliente e abre o primeiro negócio dele."
              : "Os clientes desta conta aparecem aqui."}
          </p>
        </div>
        {canRegister && (
          <Button asChild className="h-11 md:self-start">
            <Link href="/negocios?novo=1">Cadastrar cliente e negócio</Link>
          </Button>
        )}
        <div className="border-t pt-2 not-has-[a]:hidden">{children}</div>
      </Card>
    </section>
  );
}

// After the first customer, below the work of the day. The steps know by themselves when they are over, and without any the card is not there.
export function NextSteps({ children }: { children: React.ReactNode }) {
  const id = useId();
  const { data: user } = useCurrentUser();
  const { data: noContacts } = useHasNoContacts(user?.workspace?.permissions.includes("customer:read") ?? false);
  if (noContacts !== false) return null;
  return (
    <section aria-labelledby={id} className="not-has-[a]:hidden">
      <Card className="gap-2 p-4">
        <h2 id={id} className="text-base font-semibold">
          Próximos passos
        </h2>
        <div>
          {user?.workspace?.permissions.includes("customer:write") && <FirstDeal />}
          {children}
        </div>
      </Card>
    </section>
  );
}

// For who registered a customer without a deal. The lines come together: the card waits for this one.
function FirstDeal() {
  const { data: noDeals, isPending } = useHasNoDeals(true);
  if (isPending) return <span data-loading hidden />;
  if (!noDeals) return null;
  return (
    <FirstStep href="/negocios?novo=1" text="Para acompanhar uma compra ou uma venda">
      Novo negócio
    </FirstStep>
  );
}
