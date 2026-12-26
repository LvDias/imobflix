import type { Metadata } from "next";
import { Suspense } from "react";
import { AreaPage } from "@/components/shared/area-watch";
import { PropertiesPage } from "@/features/properties/list/components/properties-page";

export const metadata: Metadata = { title: "Imóveis" };

export default function Page() {
  return (
    <Suspense>
      <AreaPage area="properties">
        <PropertiesPage />
      </AreaPage>
    </Suspense>
  );
}
