import type { Metadata } from "next";
import { Suspense } from "react";
import { LeaveSection } from "@/features/customers/departure/components/leave-section";
import { MemberDeparturesLink } from "@/features/customers/departure/components/member-departures-link";
import { MembersPage } from "@/features/workspace/components/members-page";

export const metadata: Metadata = { title: "Membros" };

export default function Page() {
  return (
    <Suspense>
      <MembersPage>
        <MemberDeparturesLink />
        <LeaveSection />
      </MembersPage>
    </Suspense>
  );
}
