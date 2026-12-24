import type { Metadata } from "next";
import { Suspense } from "react";
import { MemberDeparturesPage } from "@/features/customers/departure/components/member-departures-page";

export const metadata: Metadata = { title: "Quem saiu" };

export default function Page() {
  return (
    <Suspense>
      <MemberDeparturesPage />
    </Suspense>
  );
}
