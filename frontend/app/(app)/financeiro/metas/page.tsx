import type { Metadata } from "next";
import { BudgetsPage } from "@/features/finance/budgets/components/budgets-page";

export const metadata: Metadata = { title: "Metas" };

export default function Page() {
  return <BudgetsPage />;
}
