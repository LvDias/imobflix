import type { Metadata } from "next";
import { Suspense } from "react";
import { CreateDeal, DealCounts, PropertyDeals } from "@/features/customers/board/components/property-deals";
import { AuthorizationSection } from "@/features/customers/properties/components/authorization-section";
import { CaptorActions } from "@/features/customers/properties/components/captor-actions";
import { FilesSection } from "@/features/customers/properties/components/files-section";
import { OwnersSection } from "@/features/customers/properties/components/owners-section";
import { PropertyArrivalCard } from "@/features/customers/properties/components/property-arrival-card";
import { RegistryNumberSection } from "@/features/customers/properties/components/registry-number-section";
import { RentalEndAlert } from "@/features/customers/properties/components/rental-end-alert";
import { RentalSection } from "@/features/customers/properties/components/rental-section";
import { PropertyPage, type ExtraSection } from "@/features/properties/record/components/property-page";
import type { Property } from "@/features/properties/shared/api/use-properties";
import { HeaderAction } from "./header-action";

export const metadata: Metadata = { title: "Imóvel" };

function Notices({ property }: { property: Property }) {
  return (
    <>
      <PropertyArrivalCard property={property} />
      <RentalEndAlert property={property} />
    </>
  );
}

const deals = { Create: HeaderAction, CreateOfTeam: CreateDeal, OfTeam: PropertyDeals, Counts: DealCounts };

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
    id: "autorizacao",
    title: "Autorização para anunciar",
    place: { after: "location" },
    Content: AuthorizationSection,
  },
  {
    id: "locacao",
    title: "Locação",
    place: { after: "location" },
    onlyForRent: true,
    Content: RentalSection,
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
  {
    id: "arquivos",
    title: "Arquivos",
    place: { after: "location" },
    permission: "customer:document",
    Content: FilesSection,
  },
];

export default function Page({ params }: { params: Promise<{ id: string }> }) {
  return (
    <Suspense>
      {params.then(({ id }) => (
        <PropertyPage key={id} id={id} extra={extra} deals={deals} Notice={Notices} Captor={CaptorActions} />
      ))}
    </Suspense>
  );
}
