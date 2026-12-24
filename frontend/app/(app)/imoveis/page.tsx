import type { Metadata } from "next";
import { Suspense } from "react";
import { PropertiesPage } from "@/features/properties/list/components/properties-page";

export const metadata: Metadata = { title: "Imóveis" };

export default function Page() {
  return (
    <Suspense>
      <PropertiesPage />
    </Suspense>
  );
}
