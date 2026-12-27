import type { Metadata } from "next";
import { Suspense } from "react";
import { CreateDevelopmentDeal, DevelopmentDeals } from "@/features/customers/board/components/development-deals";
import { DevelopmentFiles } from "@/features/customers/properties/components/development-files";
import { DevelopmentPage } from "@/features/properties/developments/components/development-page";
import { SendFloorPlan, SendNotices } from "./send-floor-plan";

export const metadata: Metadata = { title: "Empreendimento" };

const deals = { Section: DevelopmentDeals, Create: CreateDevelopmentDeal };
const send = { Plan: SendFloorPlan, Notices: SendNotices };

export default function Page({ params }: { params: Promise<{ id: string }> }) {
  return <Suspense>{params.then(({ id }) => <DevelopmentPage key={id} id={id} deals={deals} send={send} files={DevelopmentFiles} />)}</Suspense>;
}
