import type { Metadata } from "next";
import { Suspense } from "react";
import { DealsPage } from "@/features/customers/board/components/deals-page";
import { EndingSheet } from "@/features/customers/closing/components/ending-sheet";

export const metadata: Metadata = { title: "Negócios" };

export default function Page() {
  return (
    <Suspense>
      <DealsPage EndingSheet={EndingSheet} />
    </Suspense>
  );
}
