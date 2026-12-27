import type { Metadata } from "next";
import {
  ArrivalsBlock,
  BirthdaysBlock,
  FirstCustomer,
  NewLeadsBlock,
  NextSteps,
  DeparturesBlock,
  NoticesBlock,
  OpenProposalsBlock,
  ErasuresBlock,
  RequestsBlock,
  StoppedDealsBlock,
  TodayBlock,
} from "@/features/customers/agenda/components/home-blocks";
import { MyArrivalsBlock, RequestTermsBlock } from "@/features/customers/departure/components/my-arrivals-block";
import { CatalogueBlock } from "@/features/catalogue/home/components/catalogue-block";
import { MonthNoticesBlock } from "@/features/customers/properties/components/month-notices";
import { ChargesBlock } from "@/features/finance/charges/components/home-block";
import { HomePage, type HomeEntry } from "@/features/home/components/home-page";
import { FirstStepsBook } from "@/features/finance/shared/components/first-steps-book";
import { AuthorizationNoticesBlock } from "@/features/properties/home/components/authorization-notices";
import { FollowedDealsBlock } from "@/features/properties/home/components/followed-deals";
import { FirstStepsProperties } from "@/features/properties/home/components/first-steps-properties";
import { PropertyArrivalsBlock } from "@/features/properties/home/components/property-arrivals";
import { PriceListNoticesBlock } from "@/features/properties/home/components/price-list-notices";
import { ReservationNoticesBlock } from "@/features/properties/home/components/reservation-notices";
import { RentalNoticesBlock } from "@/features/properties/home/components/rental-notices";
import { PropertySearch } from "@/features/properties/search/components/property-search";
import { FirstStepsProfile } from "@/features/profile/components/first-steps-profile";
import { OffSiteBlock } from "@/features/my-site/components/off-site-block";
import { TermsNotice } from "@/features/terms/components/terms-notice";

export const metadata: Metadata = { title: "Início" };

const entries: HomeEntry[] = [
  { id: "today", permission: "customer:read", block: <TodayBlock PropertySearch={PropertySearch} /> },
  { id: "late-months", permission: "property:read", block: <MonthNoticesBlock kind="late" /> },
  { id: "transfers", permission: "property:read", block: <MonthNoticesBlock kind="transfer" /> },
  { id: "charges", permission: "finance:access", block: <ChargesBlock /> },
  { id: "open-proposals", permission: "customer:read", block: <OpenProposalsBlock /> },
  { id: "birthdays", permission: "customer:read", block: <BirthdaysBlock /> },
  { id: "stopped-deals", permission: "customer:read", block: <StoppedDealsBlock /> },
  // Somebody waits for the answer, and a request lasts 7 days.
  { id: "catalogue", permission: "workspace:write", block: <CatalogueBlock /> },
  // Of the next weeks, and what asks for nothing: after the work of the day.
  { id: "authorizations", permission: "property:read", block: <AuthorizationNoticesBlock /> },
  { id: "off-site", permission: "workspace:write", block: <OffSiteBlock /> },
  { id: "rentals", permission: "property:read", block: <RentalNoticesBlock /> },
  { id: "price-lists", permission: "property:read", block: <PriceListNoticesBlock /> },
  { id: "reservations", permission: "property:read", block: <ReservationNoticesBlock /> },
  { id: "followed-deals", permission: "property:read", block: <FollowedDealsBlock /> },
];

export default function Page() {
  const start = (
    <>
      <RequestTermsBlock />
      <MyArrivalsBlock />
      <ErasuresBlock />
      <NewLeadsBlock />
      <ArrivalsBlock />
      <PropertyArrivalsBlock />
      <RequestsBlock />
      <DeparturesBlock />
      <NoticesBlock />
      <FirstCustomer>
        <FirstStepsProperties />
        <FirstStepsBook />
        <FirstStepsProfile />
      </FirstCustomer>
    </>
  );
  const end = (
    <NextSteps>
      <FirstStepsProperties />
      <FirstStepsBook />
    </NextSteps>
  );
  return (
    <>
      <TermsNotice />
      <HomePage entries={entries} start={start} end={end} />
    </>
  );
}
