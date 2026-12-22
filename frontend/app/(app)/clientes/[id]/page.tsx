import type { Metadata } from "next";
import { Suspense } from "react";
import { ContactPage } from "@/features/customers/contacts/components/contact-page";

export const metadata: Metadata = { title: "Cliente" };

export default function Page({ params }: { params: Promise<{ id: string }> }) {
  return (
    <Suspense>
      {params.then(({ id }) => (
        <ContactPage key={id} id={id} />
      ))}
    </Suspense>
  );
}
