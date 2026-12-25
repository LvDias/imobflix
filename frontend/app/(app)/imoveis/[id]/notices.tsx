"use client";

import { PropertyArrivalCard } from "@/features/customers/properties/components/property-arrival-card";
import { RentalEndAlert } from "@/features/customers/properties/components/rental-end-alert";
import type { Property } from "@/features/properties/shared/api/use-properties";

export function Notices({ property }: { property: Property }) {
  return (
    <>
      <PropertyArrivalCard property={property} />
      <RentalEndAlert property={property} />
    </>
  );
}
