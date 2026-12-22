import type { Metadata } from "next";
import { Suspense } from "react";
import { SecurityPage } from "@/features/security/components/security-page";

export const metadata: Metadata = { title: "Segurança" };

export default function Page() {
  return (
    <Suspense>
      <SecurityPage />
    </Suspense>
  );
}
