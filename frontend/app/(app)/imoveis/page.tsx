import type { Metadata } from "next";
import { Suspense } from "react";
import { LateRentsCount } from "@/features/customers/properties/components/late-rents-count";
import { PropertiesPage } from "@/features/properties/list/components/properties-page";

export const metadata: Metadata = { title: "Imóveis" };

export default function Page() {
  return (
    <Suspense>
      <PropertiesPage lateRents={<LateRentsCount />} />
    </Suspense>
  );
}
