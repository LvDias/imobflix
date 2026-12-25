import type { Metadata } from "next";
import { Suspense } from "react";
import { LateRentsCount } from "@/features/customers/properties/components/late-rents-count";
import { DevelopmentsPage } from "@/features/properties/developments/components/developments-page";

export const metadata: Metadata = { title: "Empreendimentos" };

export default function Page() {
  return (
    <Suspense>
      <DevelopmentsPage lateRents={<LateRentsCount />} />
    </Suspense>
  );
}
