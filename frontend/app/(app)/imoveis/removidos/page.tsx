import type { Metadata } from "next";
import { Suspense } from "react";
import { RemovedPropertiesPage } from "@/features/properties/removed/components/removed-properties-page";

export const metadata: Metadata = { title: "Imóveis removidos" };

export default function Page() {
  return (
    <Suspense>
      <RemovedPropertiesPage />
    </Suspense>
  );
}
