import type { Metadata } from "next";
import { Suspense } from "react";
import { DealsPage } from "@/features/customers/board/components/deals-page";

export const metadata: Metadata = { title: "Negócios" };

export default function Page() {
  return (
    <Suspense>
      <DealsPage />
    </Suspense>
  );
}
