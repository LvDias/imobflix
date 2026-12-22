import type { Metadata } from "next";
import { InvitationPage } from "@/features/workspace/components/invitation-page";

export const metadata: Metadata = { title: "Convite" };

export default function Page() {
  return <InvitationPage />;
}
