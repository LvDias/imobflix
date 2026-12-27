"use client";

import { PropertyVisits } from "@/features/customers/properties/components/property-visits";
import { PropertySearch } from "@/features/properties/search/components/property-search";

type Section = Omit<React.ComponentProps<typeof PropertyVisits>, "PropertySearch">;

export function Visits({ id, title, property }: Section) {
  return <PropertyVisits id={id} title={title} property={property} PropertySearch={PropertySearch} />;
}
