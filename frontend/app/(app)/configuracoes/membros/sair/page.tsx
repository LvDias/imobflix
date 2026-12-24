import type { Metadata } from "next";
import { Suspense } from "react";
import { LeavePage } from "@/features/customers/departure/components/leave-page";

export const metadata: Metadata = { title: "Sair da imobiliária" };

export default function Page() {
  return (
    <Suspense>
      <LeavePage />
    </Suspense>
  );
}
