import type { Metadata } from "next";
import { Suspense } from "react";
import { RentalMonthsOnly } from "@/components/shared/page-permission";
import { DueRentalsPage } from "@/features/customers/properties/components/due-rentals-page";
import { LateRentsCount } from "@/features/customers/properties/components/late-rents-count";
import { PropertyAreas } from "@/features/properties/shared/components/property-areas";

export const metadata: Metadata = { title: "Aluguéis do mês" };

export default function Page() {
  return (
    <RentalMonthsOnly>
      <Suspense>
        <DueRentalsPage areas={<PropertyAreas active="rentals" lateRents={<LateRentsCount />} />} />
      </Suspense>
    </RentalMonthsOnly>
  );
}
