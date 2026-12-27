"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useRef, useState } from "react";
import { FormSheet } from "@/components/shared/form-sheet";
import { LoadMore } from "@/components/shared/load-more";
import { nothingYet } from "@/components/shared/record-rows";
import { Button } from "@/components/ui/button";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { useStageNames } from "@/features/customers/shared/api/use-stage-names";
import { reais } from "@/features/customers/shared/components/history-text";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { useCurrentUser } from "@/lib/session";
import { type DealCard } from "../api/use-deals";
import { shownAtFirst, useAllRecordDeals, useRecordDeals, type DealRecord } from "../api/use-record-deals";
import { NewDealForm, type FixedDevelopment, type FixedProperty } from "./new-deal-form";

type DealProperty = FixedProperty & { purpose: "sale" | "rent" | "sale_and_rent"; anonymized_at?: string | null };

export function DealCounts({
  propertyId,
  children,
}: {
  propertyId: string;
  children: (deals: { open: number; closed: number; total: number }) => React.ReactNode;
}) {
  const { data } = useRecordDeals({ property_id: propertyId });
  return children(data ?? { open: 0, closed: 0, total: 0 });
}

export const useCanCreateDeals = () =>
  useCurrentUser().data?.workspace?.permissions.includes("customer:write") ?? false;

export function CreateDeal({ property }: { property: DealProperty }) {
  return useCanCreateDeals() ? <CreateButton property={property} /> : null;
}

// `of` tells apart the buttons of a list.
export function CreateButton({
  property,
  development,
  of,
  ...button
}: {
  property?: FixedProperty;
  development?: FixedDevelopment;
  of?: string;
  variant?: "outline";
}) {
  const buttonRef = useRef<HTMLButtonElement>(null);
  const { show, sheet } = useSheet(buttonRef);
  const router = useRouter();
  return (
    <>
      <Button {...button} ref={buttonRef} className="h-11 w-fit md:h-9" onClick={(event) => show(event.currentTarget)}>
        Criar negócio {of && <span className="sr-only">{of}</span>}
      </Button>
      <FormSheet title="Novo negócio" {...sheet}>
        <NewDealForm
          customer={null}
          property={property}
          development={development}
          onCreated={({ id }) => {
            sheet.onOpenChange(false);
            router.push(`/negocios/${id}`);
          }}
          onClose={() => sheet.onOpenChange(false)}
        />
      </FormSheet>
    </>
  );
}

export function dealsSummary({ open, total }: { open: number; total: number }) {
  if (total === 0) return nothingYet;
  return open > 0 ? `${open} em andamento` : `${total} ${total === 1 ? "terminado" : "terminados"}`;
}

export function PropertyDeals({ property, ...section }: { id: string; title: string; property: DealProperty }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { seesOnlySome } = usePropertyAccess();
  const { data: deals } = useRecordDeals({ property_id: property.id });
  const canCreate = useCanCreateDeals() && !property.anonymized_at && property.purpose !== "rent";
  return (
    <RecordSection {...section} headingRef={headingRef} summary={deals && dealsSummary(deals)}>
      <DealsBlock
        record={{ property_id: property.id }}
        headingRef={headingRef}
        what="os negócios deste imóvel"
        empty={seesOnlySome ? "Nenhum negócio seu com este imóvel." : "Nenhum negócio com este imóvel."}
        create={canCreate && <CreateButton property={property} variant="outline" />}
      />
    </RecordSection>
  );
}

export function DealsBlock({
  record,
  headingRef,
  what,
  empty,
  create,
  noteOf,
}: {
  record: DealRecord;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
  what: string;
  empty: string;
  create: React.ReactNode;
  noteOf?: (deal: DealCard) => string;
}) {
  const listRef = useRef<HTMLUListElement>(null);
  const [isAsked, setAsked] = useState(false);
  const query = useRecordDeals(record);
  const all = useAllRecordDeals(record, isAsked);

  // Until the whole list comes, its button stands for it.
  const more = (total: number) =>
    all.data
      ? all
      : {
          hasNextPage: total > shownAtFirst,
          isFetchingNextPage: all.isFetching,
          isFetchNextPageError: all.isError,
          async fetchNextPage() {
            if (isAsked) return all.refetch();
            setAsked(true);
            return { isError: false };
          },
        };

  return (
    <RecordBlock query={query} headingRef={headingRef} what={what}>
      {({ deals, total }) => (
        <>
          {total === 0 && <p className="text-sm text-muted-foreground">{empty}</p>}
          {total === 0 && create}
          {total > 0 && (
            <ul ref={listRef} className="divide-y">
              {(all.data?.rows ?? deals).map((deal) => (
                <DealRow key={deal.id} deal={deal} note={noteOf?.(deal)} />
              ))}
            </ul>
          )}
          <LoadMore query={more(total)} listRef={listRef}>
            {all.data ? "Carregar mais" : `Ver todos (${total})`}
          </LoadMore>
        </>
      )}
    </RecordBlock>
  );
}

function DealRow({
  deal: { assignees, customer, id, stage_id, value_cents },
  note,
}: {
  deal: DealCard;
  note: string | undefined;
}) {
  const { data: stages } = useStageNames();
  return (
    <li tabIndex={-1} className="space-y-1 py-3 text-sm first:pt-0">
      <p>
        <Link href={`/negocios/${id}`} className="text-primary underline wrap-anywhere">
          {customer.name}
        </Link>
      </p>
      {note && <p className="wrap-anywhere">{note}</p>}
      <p className="wrap-anywhere">
        {[stages?.get(stage_id), ...assignees.map(({ name }) => name)].filter(Boolean).join(" · ")}
      </p>
      {typeof value_cents === "number" && <p className="text-muted-foreground tabular-nums">{reais(value_cents)}</p>}
    </li>
  );
}
