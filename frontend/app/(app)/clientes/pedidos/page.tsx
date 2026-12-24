import type { Metadata } from "next";
import { Suspense } from "react";
import { RequestsPage } from "@/features/customers/contacts/components/requests-page";

export const metadata: Metadata = { title: "Pedidos sobre quem trouxe" };

export default function Page() {
  return (
    <Suspense>
      <RequestsPage />
    </Suspense>
  );
}
