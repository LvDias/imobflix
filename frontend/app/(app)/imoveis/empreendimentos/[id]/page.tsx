import type { Metadata } from "next";
import { Suspense } from "react";
import { DevelopmentPage } from "@/features/properties/developments/components/development-page";

export const metadata: Metadata = { title: "Empreendimento" };

export default function Page({ params }: { params: Promise<{ id: string }> }) {
  return <Suspense>{params.then(({ id }) => <DevelopmentPage key={id} id={id} />)}</Suspense>;
}
