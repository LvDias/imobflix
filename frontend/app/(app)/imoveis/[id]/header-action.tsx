"use client";

import { CreateDeal } from "@/features/customers/board/components/property-deals";
import { RegisterRental } from "@/features/customers/properties/components/register-rental";
import type { DealSlots } from "@/features/properties/record/components/deal-slots";

// A property only for rent has no deals yet, but has a rental.
export function HeaderAction({ property }: React.ComponentProps<DealSlots["Create"]>) {
  const deal = <CreateDeal property={property} />;
  return property.purpose === "rent" ? <RegisterRental property={property} otherwise={deal} /> : deal;
}
