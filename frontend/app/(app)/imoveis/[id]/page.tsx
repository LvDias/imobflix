import type { Metadata } from "next";
import { Suspense } from "react";
import { PropertyPage } from "@/features/properties/record/components/property-page";

export const metadata: Metadata = { title: "Imóvel" };

export default function Page({ params }: { params: Promise<{ id: string }> }) {
  return <Suspense>{params.then(({ id }) => <PropertyPage key={id} id={id} />)}</Suspense>;
}
