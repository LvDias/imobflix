import type { Metadata } from "next";
import { Suspense } from "react";
import { RemovePage } from "@/features/customers/departure/components/remove-page";

export const metadata: Metadata = { title: "Remover da imobiliária" };

export default function Page({ params }: { params: Promise<{ id: string }> }) {
  return (
    <Suspense>
      {params.then(({ id }) => (
        <RemovePage key={id} memberId={id} />
      ))}
    </Suspense>
  );
}
