import type { Metadata } from "next";
import { Suspense } from "react";
import { CreateDeal, DealCounts, PropertyDeals } from "@/features/customers/board/components/property-deals";
import { OwnersSection } from "@/features/customers/properties/components/owners-section";
import { RegistryNumberSection } from "@/features/customers/properties/components/registry-number-section";
import { PropertyPage, type ExtraSection } from "@/features/properties/record/components/property-page";

export const metadata: Metadata = { title: "Imóvel" };

const deals = { Create: CreateDeal, Counts: DealCounts };

const extra: ExtraSection[] = [
  {
    id: "proprietarios",
    title: "Proprietários",
    place: "side",
    permission: "customer:read",
    missing: { label: "Proprietário", before: "description" },
    Content: OwnersSection,
  },
  {
    id: "negocios",
    title: "Negócios",
    place: "side",
    permission: "customer:read",
    staysErased: true,
    Content: PropertyDeals,
  },
  {
    id: "matricula",
    title: "Matrícula",
    place: { after: "location" },
    permission: "customer:document",
    hidesItself: true,
    Content: RegistryNumberSection,
  },
];

export default function Page({ params }: { params: Promise<{ id: string }> }) {
  return <Suspense>{params.then(({ id }) => <PropertyPage key={id} id={id} extra={extra} deals={deals} />)}</Suspense>;
}
