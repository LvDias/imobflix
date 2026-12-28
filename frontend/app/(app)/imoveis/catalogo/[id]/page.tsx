import type { Metadata } from "next";
import { Suspense } from "react";
import { OfferPage } from "@/features/catalogue/property/components/offer-page";

// Never the title nor the district: the tab, the history and the list of recent pages keep it.
export const metadata: Metadata = { title: "Imóvel do catálogo" };

export default function Page({ params }: { params: Promise<{ id: string }> }) {
  return (
    <Suspense>
      {params.then(({ id }) => (
        <OfferPage key={id} id={id} />
      ))}
    </Suspense>
  );
}
