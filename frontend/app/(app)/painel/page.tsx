import type { Metadata } from "next";
import { Suspense } from "react";
import { DashboardPage } from "@/features/dashboards/components/dashboard-page";

export const metadata: Metadata = { title: "Painel" };

export default function Page() {
  return (
    <Suspense>
      <DashboardPage />
    </Suspense>
  );
}
