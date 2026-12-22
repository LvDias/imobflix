import type { Metadata } from "next";
import { Suspense } from "react";
import { ContactsPage } from "@/features/customers/contacts/components/contacts-page";

export const metadata: Metadata = { title: "Clientes" };

export default function Page() {
  return (
    <Suspense>
      <ContactsPage />
    </Suspense>
  );
}
