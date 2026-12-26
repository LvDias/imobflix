"use client";

import Link from "next/link";
import { useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { useStageNames } from "@/features/customers/shared/api/use-stage-names";
import { localDateTime, nearDay } from "@/features/customers/shared/components/dates";
import { DealLink } from "@/features/customers/shared/components/deal-link";
import { partyRoleLabels, reais } from "@/features/customers/shared/components/history-text";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadMore } from "@/features/customers/shared/components/load-more";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { Timeline } from "@/features/customers/shared/components/timeline";
import { useContactDeals, useContactTimeline, useLatestContacts, type Deal } from "../api/use-record";

type Block = { id: string; title: string; contactId: string };

export const newDealPath = (contactId: string) => `/negocios?novo=1&cliente=${contactId}`;

export function DealsBlock({ contactId, readOnly = false, ...section }: Block & { readOnly?: boolean }) {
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
              {!readOnly && (
                <Button asChild variant="outline" className="h-11 md:h-9">
                  <Link href={newDealPath(contactId)}>Novo negócio</Link>
                </Button>
              )}
            </div>
          ) : (
            <>
              <ul ref={listRef} className="divide-y">
                {rows.map((deal) => (
                  <DealRow key={deal.id} deal={deal} />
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

function DealRow({ deal }: { deal: Deal }) {
  const { data: stages } = useStageNames();
  const role = deal.contact_role;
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
  contactId,
  timeline: { query: whole, update, remove },
  ...section
}: Block & { timeline: ReturnType<typeof useContactTimeline> }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [showsAll, setShowsAll] = useState(false);
  const latest = useLatestContacts(contactId);
  const query = showsAll ? whole : latest;
  return (
    <RecordSection
      {...section}
      headingRef={headingRef}
      action={
        <Button variant="outline" className="h-11 md:h-9" onClick={() => setShowsAll(!showsAll)}>
          {showsAll ? "Ver só os últimos" : "Ver tudo"}
        </Button>
      }
    >
      {query.isRefetchError && !query.isFetchNextPageError && (
        <LoadFailure
          retrying={query.isFetching}
          onRetry={() => {
            headingRef.current?.focus();
            void query.refetch();
          }}
        >
          Não foi possível atualizar.
        </LoadFailure>
      )}
      {!showsAll && query.data?.rows.length === 0 ? (
        <p className="text-sm text-muted-foreground">Nenhum contato registrado ainda.</p>
      ) : (
        <Timeline
          place="contact"
          entries={query.data?.rows}
          query={query}
          headingRef={headingRef}
          onSave={update}
          onRemove={remove}
        />
      )}
    </RecordSection>
  );
}
