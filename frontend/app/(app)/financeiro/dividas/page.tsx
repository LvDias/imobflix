import type { Metadata } from "next";
import { DebtsPage } from "@/features/finance/debts/components/debts-page";

export const metadata: Metadata = { title: "Dívidas" };

export default function Page() {
  return <DebtsPage />;
}
