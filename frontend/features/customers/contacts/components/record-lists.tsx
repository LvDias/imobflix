"use client";

import Link from "next/link";
import { useRef } from "react";
import { Button } from "@/components/ui/button";
import { useStageNames } from "@/features/customers/shared/api/use-stage-names";
import { localDateTime, nearDay } from "@/features/customers/shared/components/dates";
import { DealLink } from "@/features/customers/shared/components/deal-link";
import { FollowUpItem } from "@/features/customers/shared/components/follow-up-item";
import { NewFollowUpButton } from "@/features/customers/shared/components/follow-ups";
import { partyRoleLabels, reais } from "@/features/customers/shared/components/history-text";
import { LoadMore } from "@/features/customers/shared/components/load-more";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { Timeline } from "@/features/customers/shared/components/timeline";
import { useContactDeals, useContactFollowUps, useContactTimeline, useRoleInDeal, type Deal } from "../api/use-record";
import { RecordBlock } from "./record-block";

type Block = { id: string; title: string; contactId: string };

export function FollowUpsBlock({ contactId, ...section }: Block) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const query = useContactFollowUps(contactId);
  return (
    <RecordSection {...section} headingRef={headingRef} action={<NewFollowUpButton variant="outline" />}>
      <RecordBlock query={query} headingRef={headingRef}>
        {({ rows }) =>
          rows.length === 0 ? (
            <p className="text-sm text-muted-foreground">Nenhuma próxima ação.</p>
          ) : (
            <>
              <ul ref={listRef} className="divide-y">
                {rows.map((followUp) => (
                  <FollowUpItem key={followUp.id} followUp={followUp} headingRef={headingRef} />
                ))}
              </ul>
              <LoadMore query={query} listRef={listRef}>
                Carregar mais
              </LoadMore>
            </>
          )
        }
      </RecordBlock>
    </RecordSection>
  );
}

export const newDealPath = (contactId: string) => `/negocios?novo=1&cliente=${contactId}`;

export function DealsBlock({ contactId, ...section }: Block) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const query = useContactDeals(contactId);
  return (
    <RecordSection {...section} headingRef={headingRef}>
      <RecordBlock query={query} headingRef={headingRef}>
        {({ rows }) =>
          rows.length === 0 ? (
            <div className="space-y-3">
              <p className="text-sm text-muted-foreground">Nenhum negócio ainda.</p>
              <Button asChild variant="outline" className="h-11 md:h-9">
                <Link href={newDealPath(contactId)}>Novo negócio</Link>
              </Button>
            </div>
          ) : (
            <>
              <ul ref={listRef} className="divide-y">
                {rows.map((deal) => (
                  <DealRow key={deal.id} deal={deal} contactId={contactId} />
                ))}
              </ul>
              <LoadMore query={query} listRef={listRef}>
                Carregar mais
              </LoadMore>
            </>
          )
        }
      </RecordBlock>
    </RecordSection>
  );
}

function DealRow({ deal, contactId }: { deal: Deal; contactId: string }) {
  const { data: stages } = useStageNames();
  const { data: role } = useRoleInDeal(deal.id, contactId);
  const { date } = localDateTime(deal.updated_at);
  return (
    <li tabIndex={-1} className="space-y-1 py-3 text-sm first:pt-0">
      <p>
        <DealLink deal={deal} />
      </p>
      <p className="wrap-anywhere">{[stages?.get(deal.stage_id), role && partyRoleLabels[role]].filter(Boolean).join(" · ")}</p>
      <p className="flex flex-wrap gap-x-3 text-muted-foreground tabular-nums">
        {typeof deal.value_cents === "number" && <span>{reais(deal.value_cents)}</span>}
        <span>
          Última mudança: <time dateTime={deal.updated_at}>{nearDay(date)}</time>
        </span>
      </p>
    </li>
  );
}

export function TimelineBlock({
  timeline: { query, update, remove },
  ...section
}: Omit<Block, "contactId"> & { timeline: ReturnType<typeof useContactTimeline> }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  return (
    <RecordSection {...section} headingRef={headingRef}>
      <Timeline
        place="contact"
        entries={query.data?.rows}
        query={query}
        headingRef={headingRef}
        onSave={update}
        onRemove={remove}
      />
    </RecordSection>
  );
}
