"use client";

import { Hourglass } from "lucide-react";
import Link from "next/link";
import { useId, useRef } from "react";
import { businessDate } from "@/components/shared/business-date";
import { HomeBlock } from "@/components/shared/home-block";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { useFollowUpSource } from "@/features/customers/shared/api/use-follow-up-source";
import { useHasNoContacts } from "@/features/customers/shared/api/use-no-contacts";
import { useStageNames } from "@/features/customers/shared/api/use-stage-names";
import { DealLink } from "@/features/customers/shared/components/deal-link";
import { FollowUpItem } from "@/features/customers/shared/components/follow-up-item";
import { FollowUpProvider } from "@/features/customers/shared/components/follow-ups";
import { useCurrentUser } from "@/lib/session";
import {
  homeItems,
  useBirthdays,
  useFollowUpsForHome,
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

// Without a customer there is no routine to talk about: an empty block gives its place to FirstCustomer, and says nothing
// until that is known.
function useRoutine(total: number | undefined) {
  const { data: noContacts, isPending } = useHasNoContacts(true);
  return { count: total === 0 && isPending ? undefined : total, hidden: Boolean(noContacts) && !total };
}

export function TodayBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useFollowUpsForHome();
  const source = useFollowUpSource();
  const { count, hidden } = useRoutine(query.data?.meta.total);
  if (hidden) return null;
  return (
    <FollowUpProvider source={source}>
      <HomeBlock
        title="Para hoje"
        count={count}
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
  const { count, hidden } = useRoutine(stages.data && deals.data?.total);
  if (hidden) return null;
  return (
    <HomeBlock
      title="Negócios parados"
      count={count}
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
  const { count, hidden } = useRoutine(today?.length);
  if (hidden) return null;
  return (
    <HomeBlock
      title="Aniversários de hoje"
      count={count}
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
              ? "Com nome e WhatsApp ele já entra no quadro."
              : "Os clientes desta conta aparecem aqui."}
          </p>
        </div>
        {canRegister && (
          <Button asChild className="h-11 md:self-start">
            <Link href="/negocios?novo=1">Novo negócio</Link>
          </Button>
        )}
        <div className="border-t pt-2 empty:hidden">{children}</div>
      </Card>
    </section>
  );
}
