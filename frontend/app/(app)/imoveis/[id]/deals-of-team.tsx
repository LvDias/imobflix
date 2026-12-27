"use client";

import { PropertyDeals } from "@/features/customers/board/components/property-deals";
import { MatchingContacts } from "@/features/customers/properties/components/matching-contacts";
import type { DealSlots } from "@/features/properties/record/components/deal-slots";
import { Visits } from "./visits";

export function DealsOfTeam(props: React.ComponentProps<DealSlots["OfTeam"]>) {
  return (
    <>
      <PropertyDeals {...props} />
      <MatchingContacts id="quem-procura" title="Quem procura um imóvel como este" property={props.property} />
      <Visits id="visitas" title="Visitas" property={props.property} />
    </>
  );
}
