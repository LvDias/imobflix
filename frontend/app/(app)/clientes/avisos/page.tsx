import type { Metadata } from "next";
import { Suspense } from "react";
import { NoticesPage } from "@/features/customers/contacts/components/notices-page";

export const metadata: Metadata = { title: "Avisos sobre os seus clientes" };

export default function Page() {
  return (
    <Suspense>
      <NoticesPage />
    </Suspense>
  );
}
