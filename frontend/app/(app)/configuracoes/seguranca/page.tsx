import type { Metadata } from "next";
import { Suspense } from "react";
import { SecurityPage } from "@/features/security/components/security-page";
import { AcceptedRulesCard } from "@/features/workspace/components/accepted-rules-card";

export const metadata: Metadata = { title: "Segurança" };

export default function Page() {
  return (
    <Suspense>
      <SecurityPage>
        <AcceptedRulesCard />
      </SecurityPage>
    </Suspense>
  );
}
