import type { Metadata } from "next";
import { CashFlowPage } from "@/features/finance/reports/components/cash-flow-page";

export const metadata: Metadata = { title: "Fluxo de caixa" };

export default function Page() {
  return <CashFlowPage />;
}
