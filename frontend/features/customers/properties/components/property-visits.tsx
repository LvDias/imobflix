"use client";

import Link from "next/link";
import { useRef } from "react";
import { formatDay } from "@/components/shared/dates";
import { nothingYet } from "@/components/shared/record-rows";
import { useFollowUpSource } from "@/features/customers/shared/api/use-follow-up-source";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { DealLink } from "@/features/customers/shared/components/deal-link";
import { FollowUpItem } from "@/features/customers/shared/components/follow-up-item";
import { FollowUpProvider, NewVisitButton, type FollowUp } from "@/features/customers/shared/components/follow-ups";
import { LoadMore } from "@/features/customers/shared/components/load-more";
import type { PropertySlots } from "@/features/customers/shared/components/property-slots";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { cutPlace } from "@/features/customers/shared/components/visit-text";
import { useCurrentUser } from "@/lib/session";
import { usePropertyVisits } from "../api/use-property-visits";

type Section = {
  id: string;
  title: string;
  property: { id: string; code: string; title: string };
  PropertySearch?: PropertySlots["Search"];
};

const count = (total: number, one: string, many: string) => `${total} ${total === 1 ? one : many}`;

export function PropertyVisits(props: Section) {
  return usePropertyAccess().showsVisits ? <Visits {...props} /> : null;
}

function Visits({ property, PropertySearch, ...section }: Section) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const scheduledRef = useRef<HTMLUListElement>(null);
  const happenedRef = useRef<HTMLUListElement>(null);
  const source = useFollowUpSource();
  const { data: user } = useCurrentUser();
  const scheduled = usePropertyVisits(property.id, "scheduled");
  const happened = usePropertyVisits(property.id, "happened");
  const summary =
    scheduled.data &&
    happened.data &&
    ([
      happened.data.total > 0 && count(happened.data.total, "aconteceu", "aconteceram"),
      scheduled.data.total > 0 && count(scheduled.data.total, "marcada", "marcadas"),
    ]
      .filter(Boolean)
      .join(", ") ||
      nothingYet);
  return (
    <FollowUpProvider
      source={source}
      visitAt={{ action: cutPlace(property.title), visit: { property_id: property.id, property_code: property.code } }}
      PropertySearch={PropertySearch}
    >
      <RecordSection
        {...section}
        headingRef={headingRef}
        summary={summary}
        action={
          user?.workspace?.permissions.includes("customer:write") && (
            <NewVisitButton variant="outline" headingRef={headingRef} />
          )
        }
      >
        <h3 className="text-sm font-semibold">Marcadas</h3>
        <RecordBlock query={scheduled} headingRef={headingRef} what="as visitas marcadas">
          {({ rows }) =>
            rows.length === 0 ? (
              <p className="text-sm text-muted-foreground">Nenhuma visita marcada.</p>
            ) : (
              <>
                <ul ref={scheduledRef} className="divide-y">
                  {rows.map((visit) => (
                    <FollowUpItem key={visit.id} followUp={visit} headingRef={headingRef} />
                  ))}
                </ul>
                <LoadMore query={scheduled} listRef={scheduledRef}>
                  Carregar mais
                </LoadMore>
              </>
            )
          }
        </RecordBlock>
        <h3 className="text-sm font-semibold">Que aconteceram</h3>
        <RecordBlock query={happened} headingRef={headingRef} what="as visitas que aconteceram">
          {({ rows, total, customers }) =>
            total === 0 ? (
              <p className="text-sm text-muted-foreground">Nenhuma visita aconteceu ainda.</p>
            ) : (
              <>
                <p className="text-sm">
                  {count(total, "visita", "visitas")}, de {count(customers, "cliente", "clientes")}.
                </p>
                <ul ref={happenedRef} className="divide-y">
                  {rows.map((visit) => (
                    <PastVisit key={visit.id} visit={visit} />
                  ))}
                </ul>
                <LoadMore query={happened} listRef={happenedRef}>
                  Carregar mais
                </LoadMore>
              </>
            )
          }
        </RecordBlock>
        <p className="text-sm text-muted-foreground">
          Conta só as visitas dos clientes que você pode ver, marcadas em Marcar visita e concluídas com Aconteceu.
          Visitas concluídas antes de esta lista existir podem não entrar.
        </p>
      </RecordSection>
    </FollowUpProvider>
  );
}

function PastVisit({ visit: { contact, deal, due_on, due_time } }: { visit: FollowUp }) {
  return (
    <li tabIndex={-1} className="space-y-1 py-3 text-sm">
      <p className="flex flex-wrap gap-x-3 gap-y-2">
        {contact.access === "deal" || contact.is_removed ? (
          <span className="wrap-anywhere">{contact.name}</span>
        ) : (
          <Link href={`/clientes/${contact.id}`} className="text-primary underline wrap-anywhere">
            {contact.name}
          </Link>
        )}
        {deal && <DealLink deal={deal} />}
      </p>
      <p>
        <time dateTime={due_on} className="tabular-nums">
          {formatDay(due_on)}
          {due_time && ` às ${due_time.slice(0, 5)}`}
        </time>
      </p>
    </li>
  );
}
