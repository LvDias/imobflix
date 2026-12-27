import type { Metadata } from "next";
import { Suspense } from "react";
import { ContactPage } from "@/features/customers/contacts/components/contact-page";
import { PrivacyActions } from "@/features/customers/privacy/components/privacy-actions";
import { PropertySearch } from "@/features/properties/search/components/property-search";

export const metadata: Metadata = { title: "Cliente" };

export default function Page({ params }: { params: Promise<{ id: string }> }) {
  return (
    <Suspense>
      {params.then(({ id }) => (
        <ContactPage key={id} id={id} PrivacyActions={PrivacyActions} PropertySearch={PropertySearch} />
      ))}
    </Suspense>
  );
}
