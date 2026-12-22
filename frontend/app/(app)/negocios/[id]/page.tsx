import type { Metadata } from "next";
import { Suspense } from "react";
import { DealPage } from "@/features/customers/deal/components/deal-page";

export const metadata: Metadata = { title: "Negócio" };

export default function Page({ params }: { params: Promise<{ id: string }> }) {
  return (
    <Suspense>
      {params.then(({ id }) => (
        <DealPage key={id} id={id} />
      ))}
    </Suspense>
  );
}
