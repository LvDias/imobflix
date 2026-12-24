import type { Metadata } from "next";
import { Suspense } from "react";
import { ErasuresPage } from "@/features/customers/contacts/components/erasures-page";

export const metadata: Metadata = { title: "Pedidos para apagar dados" };

export default function Page() {
  return (
    <Suspense>
      <ErasuresPage />
    </Suspense>
  );
}
