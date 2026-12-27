import type { Metadata } from "next";
import { OwnConversations } from "@/features/assistant/components/own-conversations";
import { LeaveBeforeTerms } from "@/features/customers/departure/components/leave-before-terms";
import { RequestsToAnswerEntry } from "@/features/customers/departure/components/requests-to-answer-entry";
import { TermsPage } from "@/features/terms/components/terms-page";

export const metadata: Metadata = { title: "Novos Termos e Política de privacidade" };

export default function Page() {
  return (
    <TermsPage
      conversations={<OwnConversations />}
      leaving={<LeaveBeforeTerms />}
      requests={<RequestsToAnswerEntry />}
    />
  );
}
