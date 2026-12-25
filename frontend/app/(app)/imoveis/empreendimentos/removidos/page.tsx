import type { Metadata } from "next";
import { Suspense } from "react";
import { RemovedDevelopmentsPage } from "@/features/properties/developments/components/removed-developments-page";

export const metadata: Metadata = { title: "Empreendimentos removidos" };

export default function Page() {
  return (
    <Suspense>
      <RemovedDevelopmentsPage />
    </Suspense>
  );
}
