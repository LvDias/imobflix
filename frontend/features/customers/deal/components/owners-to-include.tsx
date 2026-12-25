"use client";

import { Controller, useForm } from "react-hook-form";
import { Button } from "@/components/ui/button";
import {
  canEnterDeal,
  ownerIsOut,
  useLinkedOwners,
  whyNobodyEnters,
} from "@/features/customers/shared/api/use-linked-owners";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { OwnerChoice } from "@/features/customers/shared/components/owner-choice";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { useDealWrites, type Deal } from "../api/use-deal";
import { DealForm, DealSheet, type DealFormProps } from "./deal-sheet";
import { toPartyBody } from "./party-forms";

export const withSellers = ({ parties }: Deal, ids: string[]) => [
  ...toPartyBody(parties),
  ...ids.map((contact_id) => ({ contact_id, role: "seller" as const })),
];

// While the deal of a registered property has no seller. The owner never enters by itself.
export function IncludeOwners({
  deal,
  headingRef,
  onIncluded,
}: {
  deal: Deal;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
  onIncluded: (contactId: string) => HTMLElement | null;
}) {
  const { canRead } = usePropertyAccess();
  const control = useSheet(headingRef);
  const { closed_on, linked_property, parties } = deal;
  const offers =
    canRead &&
    !closed_on &&
    linked_property?.lacks_owner_in_deal &&
    !linked_property.is_removed &&
    !parties.some(({ role }) => role === "seller");
  const owners = useLinkedOwners(offers ? linked_property.id : undefined);
  const hasNobody = owners.data?.some(canEnterDeal) === false;
  const nobody = (
    <p className="text-sm">
      {ownerIsOut} {whyNobodyEnters(owners.data ?? [])}
    </p>
  );
  if (!linked_property || ((!offers || owners.isPending) && !control.sheet.open)) return null;
  if (hasNobody && !control.sheet.open) return nobody;
  return (
    <>
      <Button variant="outline" className="h-11 w-fit md:h-9" onClick={(event) => control.show(event.currentTarget)}>
        Incluir proprietário
      </Button>
      <DealSheet title="Incluir proprietário" deal={deal} control={control}>
        {(props) =>
          // Known only here when the first reading failed.
          hasNobody ? (
            nobody
          ) : (
            <OwnersForm
              {...props}
              propertyId={linked_property.id}
              onIncluded={(id) => control.landOn(() => onIncluded(id))}
            />
          )
        }
      </DealSheet>
    </>
  );
}

function OwnersForm({
  propertyId,
  onIncluded,
  ...props
}: DealFormProps & { propertyId: string; onIncluded: (contactId: string) => void }) {
  const { deal } = props;
  const { update } = useDealWrites(deal.id);
  const form = useForm<{ owners: string[] }>({ defaultValues: { owners: [] } });
  return (
    <DealForm
      {...props}
      form={form}
      fieldNames={() => ({ parties: "owners" })}
      done="Proprietário incluído no negócio."
      saveLabel="Incluir"
      pendingLabel="Incluindo…"
      save={async ({ owners }) => {
        await update(deal.version, { parties: withSellers(deal, owners) });
        if (owners[0]) onIncluded(owners[0]);
      }}
    >
      <Controller
        control={form.control}
        name="owners"
        rules={{ validate: (owners) => owners.length > 0 || "Escolha quem incluir." }}
        render={({ field: { onChange, value }, fieldState }) => (
          <OwnerChoice
            parties={deal.parties}
            propertyId={propertyId}
            legend="Quem entra como vendedor"
            value={value}
            onChange={onChange}
            error={fieldState.error?.message}
          />
        )}
      />
    </DealForm>
  );
}
