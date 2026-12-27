import type { Metadata } from "next";
import { Suspense } from "react";
import { RequestsPage } from "@/features/catalogue/requests/components/requests-page";

export const metadata: Metadata = { title: "Pedidos de endereço" };

export default function Page() {
  return (
    <Suspense>
      <RequestsPage />
    </Suspense>
  );
}
