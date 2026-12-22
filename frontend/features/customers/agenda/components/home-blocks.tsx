"use client";

import { Hourglass, UserRoundPlus } from "lucide-react";
import Link from "next/link";
import { useRef } from "react";
import { businessDate } from "@/components/shared/business-date";
import { EmptyState } from "@/components/shared/empty-state";
import { HomeBlock } from "@/components/shared/home-block";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { useFollowUpSource } from "@/features/customers/shared/api/use-follow-up-source";
import { useStageNames } from "@/features/customers/shared/api/use-stage-names";
import { DealLink } from "@/features/customers/shared/components/deal-link";
import { FollowUpItem } from "@/features/customers/shared/components/follow-up-item";
import { FollowUpProvider } from "@/features/customers/shared/components/follow-ups";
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
