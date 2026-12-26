import type { Metadata } from "next";
import { Suspense } from "react";
import { CreateDevelopmentDeal, DevelopmentDeals } from "@/features/customers/board/components/development-deals";
import { DevelopmentPage } from "@/features/properties/developments/components/development-page";

export const metadata: Metadata = { title: "Empreendimento" };

const deals = { Section: DevelopmentDeals, Create: CreateDevelopmentDeal };

export default function Page({ params }: { params: Promise<{ id: string }> }) {
  return <Suspense>{params.then(({ id }) => <DevelopmentPage key={id} id={id} deals={deals} />)}</Suspense>;
}
