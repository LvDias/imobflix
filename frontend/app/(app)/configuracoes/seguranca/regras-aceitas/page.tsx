import type { Metadata } from "next";
import { Suspense } from "react";
import { AcceptedRulesPage } from "@/features/workspace/components/accepted-rules-page";

export const metadata: Metadata = { title: "Regras que aceitei" };

export default function Page() {
  return (
    <Suspense>
      <AcceptedRulesPage />
    </Suspense>
  );
}
