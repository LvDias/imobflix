import { Suspense } from "react";
import { CatalogueOnly } from "@/components/shared/page-permission";
import { CatalogueFrame } from "@/features/catalogue/shared/components/catalogue-frame";
import { LateRentsCount } from "@/features/customers/properties/components/late-rents-count";
import { PropertyAreas } from "@/features/properties/shared/components/property-areas";

export default function Layout({ children }: { children: React.ReactNode }) {
  return (
    <CatalogueOnly>
      <Suspense>
        <CatalogueFrame areas={<PropertyAreas active="catalogue" lateRents={<LateRentsCount />} />}>{children}</CatalogueFrame>
      </Suspense>
    </CatalogueOnly>
  );
}
