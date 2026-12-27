import type { Metadata } from "next";
import { RentalFeesOnly } from "@/components/shared/page-permission";
import { RentalFeesPage } from "@/features/finance/rental-fees/components/rental-fees-page";

export const metadata: Metadata = { title: "Taxas de aluguel" };

export default function Page() {
  return (
    <RentalFeesOnly>
      <RentalFeesPage />
    </RentalFeesOnly>
  );
}
