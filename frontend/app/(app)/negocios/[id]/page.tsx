import type { Metadata } from "next";
import { Suspense } from "react";
import { EndingSheet } from "@/features/customers/closing/components/ending-sheet";
import { DealPage } from "@/features/customers/deal/components/deal-page";
import { MergeSheet } from "@/features/customers/privacy/components/merge-sheet";

export const metadata: Metadata = { title: "Negócio" };

export default function Page({ params }: { params: Promise<{ id: string }> }) {
  return (
    <Suspense>
      {params.then(({ id }) => (
        <DealPage key={id} id={id} EndingSheet={EndingSheet} MergeSheet={MergeSheet} />
      ))}
    </Suspense>
  );
}
