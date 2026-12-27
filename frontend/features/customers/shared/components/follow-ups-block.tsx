"use client";

import { useRef } from "react";
import { useOpenFollowUps } from "../api/use-open-follow-ups";
import { FollowUpItem } from "./follow-up-item";
import { NewFollowUpButton, NewVisitButton } from "./follow-ups";
import { LoadMore } from "./load-more";
import { RecordBlock } from "./record-block";
import { RecordSection } from "./record-section";

export function FollowUpsBlock({
  place,
  ...section
}: {
  id: string;
  title: string;
  place: Parameters<typeof useOpenFollowUps>[0];
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const query = useOpenFollowUps(place);
  return (
    <RecordSection {...section} headingRef={headingRef} action={
        <div className="flex flex-wrap gap-2">
          <NewFollowUpButton variant="outline" />
          <NewVisitButton variant="outline" />
        </div>
      }>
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
