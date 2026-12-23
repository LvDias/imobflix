import type { Metadata } from "next";
import { Suspense } from "react";
import { ActivityPage } from "@/features/security/components/activity-page";

export const metadata: Metadata = { title: "Atividade de segurança" };

export default function Page() {
  return (
    <Suspense>
      <ActivityPage />
    </Suspense>
  );
}
