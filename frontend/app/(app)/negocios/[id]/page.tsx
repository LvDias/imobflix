import type { Metadata } from "next";
import { Suspense } from "react";
import { EndingSheet } from "@/features/customers/closing/components/ending-sheet";
import { DealPage } from "@/features/customers/deal/components/deal-page";
import { MergeSheet } from "@/features/customers/privacy/components/merge-sheet";
import { DealUnit } from "@/features/properties/developments/components/deal-unit";
import { DevelopmentSearch } from "@/features/properties/developments/components/development-search";
import { PlanChoice } from "@/features/properties/developments/components/plan-choice";
import { LinkedProperty } from "@/features/properties/search/components/linked-property";
import { PropertySearch } from "@/features/properties/search/components/property-search";

export const metadata: Metadata = { title: "Negócio" };

const property = { Linked: LinkedProperty, Search: PropertySearch };
const development = { Plans: PlanChoice, Search: DevelopmentSearch, Unit: DealUnit };

export default function Page({ params }: { params: Promise<{ id: string }> }) {
  return (
    <Suspense>
      {params.then(({ id }) => (
        <DealPage
          key={id}
          id={id}
          EndingSheet={EndingSheet}
          MergeSheet={MergeSheet}
          property={property}
          development={development}
        />
      ))}
    </Suspense>
  );
}
