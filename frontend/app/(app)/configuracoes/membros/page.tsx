import type { Metadata } from "next";
import { Suspense } from "react";
import { AreaPage } from "@/components/shared/area-watch";
import { LeaveSection } from "@/features/customers/departure/components/leave-section";
import { MemberDeparturesLink } from "@/features/customers/departure/components/member-departures-link";
import { MembersPage } from "@/features/workspace/components/members-page";

export const metadata: Metadata = { title: "Membros" };

export default function Page() {
  return (
    <Suspense>
      <AreaPage area="workspace-people">
        <MembersPage>
          <MemberDeparturesLink />
          <LeaveSection />
        </MembersPage>
      </AreaPage>
    </Suspense>
  );
}
