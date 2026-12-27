import type { Metadata } from "next";
import { OffersPage } from "@/features/catalogue/offer/components/offers-page";

export const metadata: Metadata = { title: "Meus no catálogo" };

export default function Page() {
  return <OffersPage />;
}
