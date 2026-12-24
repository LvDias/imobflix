import type { Metadata } from "next";
import { Suspense } from "react";
import { MyDeparturesPage } from "@/features/customers/departure/components/my-departures-page";

export const metadata: Metadata = { title: "Suas saídas" };

export default function Page() {
  return (
    <Suspense>
      <MyDeparturesPage />
    </Suspense>
  );
}
