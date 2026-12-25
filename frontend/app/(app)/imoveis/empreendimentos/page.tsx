import type { Metadata } from "next";
import { Suspense } from "react";
import { DevelopmentsPage } from "@/features/properties/developments/components/developments-page";

export const metadata: Metadata = { title: "Empreendimentos" };

export default function Page() {
  return (
    <Suspense>
      <DevelopmentsPage />
    </Suspense>
  );
}
