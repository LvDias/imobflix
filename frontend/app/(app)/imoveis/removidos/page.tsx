import type { Metadata } from "next";
import { Suspense } from "react";
import { AreaPage } from "@/components/shared/area-watch";
import { RemovedPropertiesPage } from "@/features/properties/removed/components/removed-properties-page";

export const metadata: Metadata = { title: "Imóveis removidos" };

export default function Page() {
  return (
    <Suspense>
      <AreaPage area="properties">
        <RemovedPropertiesPage />
      </AreaPage>
    </Suspense>
  );
}
