import type { Metadata } from "next";
import { Suspense } from "react";
import { RemovedPage } from "@/features/customers/privacy/components/removed-page";

export const metadata: Metadata = { title: "Clientes removidos" };

export default function Page() {
  return (
    <Suspense>
      <RemovedPage />
    </Suspense>
  );
}
