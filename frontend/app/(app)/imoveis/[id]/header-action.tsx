"use client";

import { CreateDeal } from "@/features/customers/board/components/property-deals";
import { RegisterRental } from "@/features/customers/properties/components/register-rental";
import { RentalStep } from "@/features/customers/properties/components/rental-step";
import type { DealSlots } from "@/features/properties/record/components/deal-slots";

// A property only for rent has no deals yet, but has a rental.
export function HeaderAction({ property }: React.ComponentProps<DealSlots["Create"]>) {
  if (property.purpose !== "rent") return <CreateDeal property={property} />;
  return <RegisterRental property={property} otherwise={<RentalStep property={property} />} />;
}
