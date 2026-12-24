"use client";

import { Hourglass, TriangleAlert, UserRoundPlus } from "lucide-react";
import Link from "next/link";
import { useRef } from "react";
import { businessDate } from "@/components/shared/business-date";
import { EmptyState } from "@/components/shared/empty-state";
import { HomeBlock } from "@/components/shared/home-block";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { useFollowUpSource } from "@/features/customers/shared/api/use-follow-up-source";
import { useErasuresToAnswer } from "@/features/customers/shared/api/use-erasures";
import { useStageNames } from "@/features/customers/shared/api/use-stage-names";
import { useUnseenNotices } from "@/features/customers/shared/api/use-owner-notices";
import { useRequestsToAnswer } from "@/features/customers/shared/api/use-ownership-requests";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import { DealLink } from "@/features/customers/shared/components/deal-link";
import { erasedItem } from "@/features/customers/shared/components/erasure-status";
import { FollowUpItem } from "@/features/customers/shared/components/follow-up-item";
import { FollowUpProvider } from "@/features/customers/shared/components/follow-ups";
import { NoticeCustomer, noticeMoment, noticeTitle } from "@/features/customers/shared/components/owner-notice";
import { RequestChange } from "@/features/customers/shared/components/request-change";
import { useCurrentUser } from "@/lib/session";
import {
  homeItems,
  useBirthdays,
  useFollowUpsForHome,
  useHasNoContacts,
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
  const total = query.data?.meta.total;
  if (!query.data || !total) return null;
  return (
    <HomeBlock
      title="Pedidos para responder"
      count={total}
      empty=""
      query={query}
      headingRef={headingRef}
      action={<BlockLink href="/clientes/pedidos">Ver pedidos</BlockLink>}
    >
      <ul className="divide-y">
        {query.data.data.map((request) => (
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
      </ul>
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
      isQuestion: request.waits_for_answer && !request.can_contest,
      until: (request.can_contest ? request.contest_until : request.attach_until) ?? "",
    }))
    // A question waits forever, so it is the one that only ends with an answer: the oldest first.
    .sort(
      (a, b) =>
        Number(b.isQuestion) - Number(a.isQuestion) ||
        (a.isQuestion
          ? (a.request.waiting_since ?? "").localeCompare(b.request.waiting_since ?? "")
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
        {rows.map(({ request, isQuestion, until }) => (
          <li key={request.id} className="space-y-1 py-3 text-sm wrap-anywhere">
            <p className="font-semibold">Apagar {erasedItem(request)}</p>
            <p>
              {request.contact_name && request.is_contact_removed ? (
                request.contact_name
              ) : request.contact_name ? (
                <Link
                  href={`/clientes/${request.contact_id}`}
                  className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
                >
                  {request.contact_name}
                </Link>
              ) : (
                <span className="text-muted-foreground">Cliente que você não atende mais</span>
              )}
            </p>
            <p>
              {isQuestion ? (
                <span className="flex flex-wrap items-center gap-x-2">
                  <Link
                    href={request.is_contact_removed ? "/clientes/apagamentos" : `/clientes/${request.contact_id}`}
                    className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
                  >
                    Responder <span className="sr-only">ao pedido para apagar {erasedItem(request)}</span>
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

export function NoticesBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useUnseenNotices();
  const total = query.data?.meta.total;
  if (!query.data || !total) return null;
  return (
    <HomeBlock
      title="Avisos novos"
      count={total}
      empty=""
      query={query}
      headingRef={headingRef}
      action={<BlockLink href="/clientes/avisos">Ver avisos</BlockLink>}
    >
      <ul className="divide-y">
        {query.data.data.map((notice) => (
          <li key={notice.id} className="space-y-1 py-3 text-sm wrap-anywhere">
            <p className="font-semibold">{noticeTitle(notice)}</p>
            <p><NoticeCustomer notice={notice} /></p>
            <p className="text-muted-foreground">{noticeMoment(notice)}</p>
          </li>
        ))}
      </ul>
    </HomeBlock>
  );
}

export function TodayBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useFollowUpsForHome();
  const source = useFollowUpSource();
  return (
    <FollowUpProvider source={source}>
      <HomeBlock
        title="Para hoje"
        count={query.data?.meta.total}
        empty="Tudo em dia. Nada para hoje."
        query={query}
        headingRef={headingRef}
        action={<BlockLink href="/agenda">Ver agenda</BlockLink>}
      >
        <ul className="divide-y">
          {query.data?.data.map((followUp) => (
            <FollowUpItem key={followUp.id} followUp={followUp} headingRef={headingRef} />
          ))}
        </ul>
      </HomeBlock>
    </FollowUpProvider>
  );
}

export function StoppedDealsBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const deals = useStoppedDeals();
  const stages = useStageNames();
  return (
    <HomeBlock
      title="Negócios parados"
      count={stages.data && deals.data?.total}
      empty="Nenhum negócio parado."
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

export function BirthdaysBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useBirthdays();
  const today = query.data?.filter(({ birthday_on }) => birthday_on === businessDate());
  return (
    <HomeBlock
      title="Aniversários de hoje"
      count={today?.length}
      empty="Ninguém faz aniversário hoje."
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

export function FirstCustomer() {
  const { data: user } = useCurrentUser();
  const { data: noContacts } = useHasNoContacts(Boolean(user?.workspace?.permissions.includes("customer:read")));
  if (!noContacts) return null;
  return (
    <Card className="p-4">
      <EmptyState
        icon={UserRoundPlus}
        title="Comece pelo primeiro cliente"
        description="Com nome e WhatsApp ele já entra no quadro."
        action={
          <Button asChild className="h-11 md:h-9">
            <Link href="/negocios">Novo negócio</Link>
          </Button>
        }
      />
    </Card>
  );
}
