import type { Metadata } from "next";
import { Suspense } from "react";
import { ConversationsLink } from "@/features/assistant/components/assistant-entry";
import { MyDeparturesCard } from "@/features/customers/departure/components/my-departures-card";
import { SecurityPage } from "@/features/security/components/security-page";
import { TermsCard } from "@/features/terms/components/terms-card";
import { AcceptedRulesCard } from "@/features/workspace/components/accepted-rules-card";

export const metadata: Metadata = { title: "Segurança" };

export default function Page() {
  return (
    <Suspense>
      <SecurityPage conversationsLink={<ConversationsLink>Leia lá</ConversationsLink>}>
        <TermsCard />
        <AcceptedRulesCard />
        <MyDeparturesCard />
      </SecurityPage>
    </Suspense>
  );
}
