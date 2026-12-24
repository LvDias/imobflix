import type { Metadata } from "next";
import { Suspense } from "react";
import { MemberDeparturesLink } from "@/features/customers/departure/components/member-departures-link";
import { MembersPage } from "@/features/workspace/components/members-page";

export const metadata: Metadata = { title: "Membros" };

export default function Page() {
  return (
    <Suspense>
      <MembersPage>
        <MemberDeparturesLink />
      </MembersPage>
    </Suspense>
  );
}
