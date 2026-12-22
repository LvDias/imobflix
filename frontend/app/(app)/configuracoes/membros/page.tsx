import type { Metadata } from "next";
import { Suspense } from "react";
import { MembersPage } from "@/features/workspace/components/members-page";

export const metadata: Metadata = { title: "Membros" };

export default function Page() {
  return (
    <Suspense>
      <MembersPage />
    </Suspense>
  );
}
