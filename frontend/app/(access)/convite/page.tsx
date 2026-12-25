import type { Metadata } from "next";
import { ContinueSignUp } from "@/features/sign-up/components/continue-sign-up";
import { InvitationPage } from "@/features/workspace/components/invitation-page";

export const metadata: Metadata = { title: "Convite" };

export default function Page() {
  return <InvitationPage continueSignUp={<ContinueSignUp />} />;
}
