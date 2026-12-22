import type { Metadata } from "next";
import { OverviewPage } from "@/features/finance/reports/components/overview-page";

export const metadata: Metadata = { title: "Resumo · Financeiro" };

export default function Page() {
  return <OverviewPage />;
}
