"use client";

import { OwnConversations } from "@/features/assistant/components/own-conversations";
import { LeaveBeforeTerms } from "@/features/customers/departure/components/leave-before-terms";
import { RequestsToAnswerEntry } from "@/features/customers/departure/components/requests-to-answer-entry";
import { TermsPage } from "@/features/terms/components/terms-page";
import { legalVersions } from "@/lib/legal";

// The real list is empty until the texts are published.
legalVersions.splice(
  0,
  Infinity,
  { number: "1.1", effectiveOn: "2027-01-15", changes: ["Uma mudança de exemplo, comprida o bastante para passar de uma linha em 360 px."] },
  { number: "1.0", effectiveOn: "2026-12-30", changes: ["Outra mudança de exemplo.", "Mais uma."] },
  { number: "0.1", effectiveOn: "2026-12-21", changes: [] },
);

export function TermsExample() {
  return (
    <TermsPage
      conversations={<OwnConversations />}
      leaving={<LeaveBeforeTerms />}
      requests={<RequestsToAnswerEntry />}
    />
  );
}
