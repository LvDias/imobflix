import type { Metadata } from "next";
import { LeadFormsPage } from "@/features/customers/settings/components/lead-forms-page";

export const metadata: Metadata = { title: "Formulários do site" };

export default function Page() {
  return <LeadFormsPage />;
}
