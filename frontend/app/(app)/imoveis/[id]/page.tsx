import type { Metadata } from "next";
import { Suspense } from "react";
import { CatalogueSection } from "@/features/catalogue/offer/components/catalogue-section";
import { CreateDeal, DealCounts, PropertyDeals } from "@/features/customers/board/components/property-deals";
import { AuthorizationSection } from "@/features/customers/properties/components/authorization-section";
import { CaptorActions } from "@/features/customers/properties/components/captor-actions";
import { FilesSection } from "@/features/customers/properties/components/files-section";
import { MatchingContacts } from "@/features/customers/properties/components/matching-contacts";
import { OwnersSection } from "@/features/customers/properties/components/owners-section";
import { PropertyReferralSection } from "@/features/customers/properties/components/property-referral-section";
import { RegistryNumberSection } from "@/features/customers/properties/components/registry-number-section";
import { RentalSection } from "@/features/customers/properties/components/rental-section";
import { PropertyPage, type ExtraSection } from "@/features/properties/record/components/property-page";
import { SiteSection } from "@/features/my-site/components/site-section";
import { AdTexts } from "./ad-texts";
import { DealsOfTeam } from "./deals-of-team";
import { HeaderAction } from "./header-action";
import { Notices } from "./notices";
import { SendProperty } from "./send-property";
import { TopReadings } from "./top-readings";
import { Visits } from "./visits";

export const metadata: Metadata = { title: "Imóvel" };

const deals = { Create: HeaderAction, CreateOfTeam: CreateDeal, OfTeam: DealsOfTeam, Counts: DealCounts };

const extra: ExtraSection[] = [
  {
    id: "proprietarios",
    title: "Proprietários",
    group: "people",
    permission: "customer:read",
    missing: { label: "Proprietário", before: "description" },
    Content: OwnersSection,
  },
  {
    id: "indicado-por",
    title: "Indicado por",
    group: "people",
    permission: "customer:read",
    Content: PropertyReferralSection,
  },
  {
    id: "autorizacao",
    title: "Autorização para anunciar",
    group: "people",
    Content: AuthorizationSection,
  },
  {
    id: "catalogo",
    title: "Catálogo",
    group: "people",
    Content: CatalogueSection,
  },
  {
    id: "negocios",
    title: "Negócios",
    group: "people",
    permission: "customer:read",
    staysErased: true,
    Content: PropertyDeals,
  },
  {
    id: "quem-procura",
    title: "Quem procura um imóvel como este",
    group: "people",
    permission: "customer:read",
    Content: MatchingContacts,
  },
  {
    id: "visitas",
    title: "Visitas",
    group: "people",
    permission: "customer:read",
    Content: Visits,
  },
  {
    id: "locacao",
    title: "Locação",
    group: "people",
    onlyForRent: true,
    Content: RentalSection,
  },
  {
    id: "matricula",
    title: "Matrícula",
    group: "papers",
    permission: "customer:document",
    hidesItself: true,
    Content: RegistryNumberSection,
  },
  {
    id: "arquivos",
    title: "Arquivos",
    group: "papers",
    permission: "customer:document",
    Content: FilesSection,
  },
  {
    id: "textos-do-anuncio",
    title: "Textos do anúncio",
    group: "property",
    Content: AdTexts,
  },
  {
    id: "site",
    title: "Site",
    group: "property",
    permission: "workspace:write",
    Content: SiteSection,
  },
];

export default function Page({ params }: { params: Promise<{ id: string }> }) {
  return (
    <Suspense>
      {params.then(({ id }) => (
        <PropertyPage
          key={id}
          id={id}
          extra={extra}
          deals={deals}
          Notice={Notices}
          Captor={CaptorActions}
          Send={SendProperty}
          TopReadings={TopReadings}
        />
      ))}
    </Suspense>
  );
}
