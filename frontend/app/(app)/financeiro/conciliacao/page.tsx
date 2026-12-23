import type { Metadata } from "next";
import { ReconciliationPage } from "@/features/finance/reconciliation/components/reconciliation-page";

export const metadata: Metadata = { title: "Conciliação" };

export default function Page() {
  return <ReconciliationPage />;
}
