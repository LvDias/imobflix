"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { FormSheet, useAfterSuccess } from "@/components/shared/form-sheet";
import { Button } from "@/components/ui/button";
import { useStageNames } from "@/features/customers/shared/api/use-stage-names";
import { reais } from "@/features/customers/shared/components/history-text";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { useCurrentUser } from "@/lib/session";
import { useRefreshDeals, type DealCard } from "../api/use-deals";
import { usePropertyDeals } from "../api/use-property-deals";
import { NewDealForm, type FixedProperty } from "./new-deal-form";

type DealProperty = FixedProperty & { purpose: "sale" | "rent" | "sale_and_rent"; anonymized_at?: string | null };

const shownAtFirst = 5;

export function DealCounts({
  propertyId,
  children,
}: {
  propertyId: string;
  children: (deals: { open: number; closed: number; total: number }) => React.ReactNode;
}) {
  const { data } = usePropertyDeals(propertyId);
  return children(data ?? { open: 0, closed: 0, total: 0 });
}

export function CreateDeal({ property }: { property: DealProperty }) {
  const canWrite = useCurrentUser().data?.workspace?.permissions.includes("customer:write");
  if (!canWrite) return null;
  if (property.purpose === "rent") {
    return <p className="text-sm text-muted-foreground">Negócios de locação ainda não estão disponíveis.</p>;
  }
  return <CreateButton property={property} />;
}

function CreateButton({ property, ...button }: { property: DealProperty; variant?: "outline" }) {
  const buttonRef = useRef<HTMLButtonElement>(null);
  const { show, sheet } = useSheet(buttonRef);
  const refresh = useRefreshDeals();
  const router = useRouter();
  const afterSuccess = useAfterSuccess();
  return (
    <>
      <Button {...button} ref={buttonRef} className="h-11 w-fit md:h-9" onClick={(event) => show(event.currentTarget)}>
        Criar negócio
      </Button>
      <FormSheet title="Novo negócio" {...sheet}>
        <NewDealForm
          customer={null}
          property={property}
          onCreated={async ({ id }) => {
            toast.success("Negócio criado.");
            const close = () => sheet.onOpenChange(false);
            afterSuccess(() => {
              close();
              router.push(`/negocios/${id}`);
            }, close);
            // After: the first deal of the property takes this button away.
            await refresh();
          }}
        />
      </FormSheet>
    </>
  );
}

export function PropertyDeals({ property, ...section }: { id: string; title: string; property: DealProperty }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const afterRedraw = useAfterRedraw();
  const query = usePropertyDeals(property.id);
  const canWrite = useCurrentUser().data?.workspace?.permissions.includes("customer:write");
  const [all, setAll] = useState(false);
  return (
    <RecordSection {...section} headingRef={headingRef}>
      <RecordBlock query={query} headingRef={headingRef} what="os negócios deste imóvel">
        {({ deals, total }) => (
          <>
            {total === 0 && <p className="text-sm text-muted-foreground">Nenhum negócio com este imóvel.</p>}
            {total === 0 && canWrite && !property.anonymized_at && property.purpose !== "rent" && (
              <CreateButton property={property} variant="outline" />
            )}
            {total > 0 && (
              <ul ref={listRef} className="divide-y">
                {(all ? deals : deals.slice(0, shownAtFirst)).map((deal) => (
                  <DealRow key={deal.id} deal={deal} />
                ))}
              </ul>
            )}
            {!all && total > shownAtFirst && (
              <Button
                variant="outline"
                className="h-11 w-full md:h-9 md:w-fit"
                onClick={() => {
                  setAll(true);
                  afterRedraw(() => {
                    const next = listRef.current?.children[shownAtFirst];
                    if (next instanceof HTMLElement) next.focus();
                  });
                }}
              >
                Ver todos ({total})
              </Button>
            )}
          </>
        )}
      </RecordBlock>
    </RecordSection>
  );
}

function DealRow({ deal: { assignees, customer, id, stage_id, value_cents } }: { deal: DealCard }) {
  const { data: stages } = useStageNames();
  return (
    <li tabIndex={-1} className="space-y-1 py-3 text-sm first:pt-0">
      <p>
        <Link href={`/negocios/${id}`} className="text-primary underline wrap-anywhere">
          {customer.name}
        </Link>
      </p>
      <p className="wrap-anywhere">
        {[stages?.get(stage_id), ...assignees.map(({ name }) => name)].filter(Boolean).join(" · ")}
      </p>
      {typeof value_cents === "number" && <p className="text-muted-foreground tabular-nums">{reais(value_cents)}</p>}
    </li>
  );
}
